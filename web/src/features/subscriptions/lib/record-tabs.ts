import type { FeatureKey, SubscriptionDetail } from "../types"

export type RecordTab =
  | "overview"
  | "domains"
  | "deploy"
  | "services"
  | "env"
  | "php"
  | "databases"
  | "backups"
  | "mail"
  | "cron"
  | "terminal"
  | "observability"

/** A subscription shows everything the hosting account has, always in this order. */
const SUBSCRIPTION_TABS: readonly RecordTab[] = [
  "overview",
  "domains",
  "deploy",
  "php",
  "databases",
  "backups",
  "mail",
  "cron",
  "terminal",
  "observability",
]

/** An own project: what every project has; its features follow. */
const PROJECT_TABS: readonly RecordTab[] = [
  "overview",
  "deploy",
  "services",
  "env",
  "domains",
  "observability",
]

type Record = Pick<SubscriptionDetail, "customer_id" | "features">

export const isOwn = (record: Pick<Record, "customer_id">) =>
  record.customer_id === null

export const showsFeature = (record: Record, key: FeatureKey) =>
  !isOwn(record) || record.features.some((f) => f.key === key && f.shown)

/** The tab a `?tab=` address means here; the two kinds of record split some parts differently. */
export function resolveTab(record: Record, search: URLSearchParams): RecordTab {
  const asked = search.get("tab")
  if (isOwn(record)) {
    // Stacks have their own tab in a project.
    if (asked === "domains" && search.has("stack")) return "services"
    const tabs = [...PROJECT_TABS, ...record.features.map((f) => f.key)]
    return tabs.find((t) => t === asked) ?? "overview"
  }
  if (asked === "services") return "domains"
  if (asked === "env") return "deploy"
  return SUBSCRIPTION_TABS.find((t) => t === asked) ?? "overview"
}

/** The tabs to show. The open one is always there, so a link to a hidden feature works. */
export function tabsOf(record: Record, open: RecordTab): RecordTab[] {
  if (!isOwn(record)) return [...SUBSCRIPTION_TABS]
  return [
    ...PROJECT_TABS,
    ...record.features
      .filter((f) => f.shown || f.key === open)
      .map((f) => f.key),
  ]
}
