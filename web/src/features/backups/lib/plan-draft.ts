import type { BackupContent } from "../types"
import type { Plan, PlanInput, PlanSubscription } from "../plan-types"

/** The plan form's state: the writable fields, excludes as typed. */
export type PlanDraft = Omit<PlanInput, "excludes"> & { excludes: string }

export type SetDraft = <K extends keyof PlanDraft>(
  key: K,
  value: PlanDraft[K]
) => void

export const FULL: BackupContent = { files: true, databases: true, mail: true }
export const CONTENT_KEYS = ["files", "databases", "mail"] as const

export const isFull = (c: BackupContent) => c.files && c.databases && c.mail

const DEFAULT_EXCLUDES = [
  "logs",
  ".cache",
  "httpdocs/cache",
  "repo/node_modules",
]

/** A new plan: nightly, panel + all subscriptions to local storage (the server's defaults). */
export function newDraft(): PlanDraft {
  return {
    name: "",
    enabled: true,
    destination_id: null,
    frequency: "daily",
    every_hours: 24,
    times: [],
    hour: 3,
    minute: 0,
    weekday: 1,
    day_of_month: 1,
    mode: "incremental",
    keep_last: 0,
    keep_daily: 7,
    keep_weekly: 4,
    keep_monthly: 0,
    include_panel: true,
    subscriptions: "all",
    content: { ...FULL },
    excludes: DEFAULT_EXCLUDES.join(", "),
    concurrency: 1,
    selected: [],
  }
}

export function toDraft(p: Plan): PlanDraft {
  return {
    name: p.name,
    enabled: p.enabled,
    destination_id: p.destination_id,
    frequency: p.frequency,
    every_hours: p.every_hours,
    times: [...p.times],
    hour: p.hour,
    minute: p.minute,
    weekday: p.weekday,
    day_of_month: p.day_of_month,
    mode: p.mode,
    keep_last: p.keep_last,
    keep_daily: p.keep_daily,
    keep_weekly: p.keep_weekly,
    keep_monthly: p.keep_monthly,
    include_panel: p.include_panel,
    subscriptions: p.subscriptions,
    content: { ...p.content },
    excludes: p.excludes.join(", "),
    concurrency: p.concurrency,
    selected: p.selected.map((s) => ({
      subscription_id: s.subscription_id,
      listed: s.listed,
      content: { ...s.content },
    })),
  }
}

/**
 * The request body: exactly the writable keys (the server denies unknown fields). The list
 * marks only count for except/only; entries that change nothing are dropped.
 */
export function toInput(d: PlanDraft): PlanInput {
  const listing = d.subscriptions === "except" || d.subscriptions === "only"
  const selected: PlanSubscription[] = d.selected
    .map((s) => ({
      subscription_id: s.subscription_id,
      listed: listing && s.listed,
      content: { ...s.content },
    }))
    .filter((s) => s.listed || !isFull(s.content))
  return {
    name: d.name.trim(),
    enabled: d.enabled,
    destination_id: d.destination_id,
    frequency: d.frequency,
    every_hours: d.every_hours,
    times: d.frequency === "times" ? d.times : [],
    hour: d.hour,
    minute: d.minute,
    weekday: d.weekday,
    day_of_month: d.day_of_month,
    mode: d.mode,
    keep_last: d.keep_last,
    keep_daily: d.keep_daily,
    keep_weekly: d.keep_weekly,
    keep_monthly: d.keep_monthly,
    include_panel: d.include_panel,
    subscriptions: d.subscriptions,
    content: { ...d.content },
    excludes: d.excludes
      .split(",")
      .map((x) => x.trim())
      .filter(Boolean),
    concurrency: d.concurrency,
    selected,
  }
}

/** Updates (or adds) the entry of one subscription. */
export function withEntry(
  selected: PlanSubscription[],
  id: number,
  change: (s: PlanSubscription) => PlanSubscription
): PlanSubscription[] {
  const current = selected.find((s) => s.subscription_id === id) ?? {
    subscription_id: id,
    listed: false,
    content: { ...FULL },
  }
  const next = change(current)
  const rest = selected.filter((s) => s.subscription_id !== id)
  return [...rest, next]
}
