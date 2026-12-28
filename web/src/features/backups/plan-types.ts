import type { BackupContent, BackupMode } from "./types"

export type PlanFrequency = "hours" | "times" | "daily" | "weekly" | "monthly"
export type PlanSelection = "all" | "except" | "only" | "none"
export type RunStatus =
  "running" | "succeeded" | "partial" | "failed" | "skipped"
export type RunItemStatus = "pending" | "running" | "succeeded" | "failed"

/** A subscription the plan treats specially: in the except/only list, or with less content. */
export type PlanSubscription = {
  subscription_id: number
  /** Filled in when read; ignored on save. */
  domain?: string
  /** In the plan's except/only list. */
  listed: boolean
  content: BackupContent
}

/** The writable fields of a plan (`POST`/`PUT /backup-plans`; the server denies other keys). */
export type PlanInput = {
  name: string
  enabled: boolean
  /** null = built-in Local storage. */
  destination_id: number | null
  frequency: PlanFrequency
  /** 1, 2, 3, 4, 6, 8, 12 or 24 (frequency `hours`). */
  every_hours: number
  /** "HH:MM" (frequency `times`). */
  times: string[]
  hour: number
  minute: number
  /** ISO weekday, 1 = Monday .. 7. */
  weekday: number
  /** 1..28. */
  day_of_month: number
  mode: BackupMode
  keep_last: number
  keep_daily: number
  keep_weekly: number
  keep_monthly: number
  include_panel: boolean
  subscriptions: PlanSelection
  content: BackupContent
  excludes: string[]
  /** 1..4 subscriptions at a time. */
  concurrency: number
  selected: PlanSubscription[]
}

export type Run = {
  id: number
  plan_id: number
  trigger: "schedule" | "manual"
  slot: string | null
  status: RunStatus
  items_total: number
  items_failed: number
  size_bytes: number
  uploaded_bytes: number
  error: string | null
  started_at: string
  finished_at: string | null
}

export type RunItem = {
  id: number
  kind: "panel" | "subscription"
  subscription_id: number | null
  label: string
  backup_id: number | null
  status: RunItemStatus
  size_bytes: number
  uploaded_bytes: number
  error: string | null
  /** Succeeded, but unreadable paths were left out of the backup. */
  warning: string | null
  started_at: string | null
  finished_at: string | null
}

export type RunDetail = Run & { plan_name: string; items: RunItem[] }

export type Plan = PlanInput & {
  id: number
  destination_name: string
  destination_kind: string
  selected: (PlanSubscription & { domain: string })[]
  last_run: Run | null
  /** UTC; null when disabled. */
  next_run: string | null
  created_at: string
  updated_at: string
}

export type ProjectPlanMembership = {
  id: number
  name: string
  enabled: boolean
  included: boolean
  has_content: boolean
  panel_only: boolean
  last_project: boolean
}
