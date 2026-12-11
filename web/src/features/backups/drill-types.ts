export type DrillStatus = "running" | "ok" | "failed"

export type DrillDatabase = {
  name: string
  engine: string
  tables: number
  /** Rows counted in the restored tables (absent in results of older versions). */
  rows?: number
}

/** What a passed test read and restored. */
export type DrillChecked = {
  mode?: BackupModeName
  destination?: string | null
  /** Data blocks read (incremental snapshots). */
  chunks?: number
  files?: number
  bytes?: number
  mail_messages?: number | null
  databases?: DrillDatabase[]
}

type BackupModeName = "incremental" | "archive"

/** A restore test: the latest backup restored into throwaway databases. */
export type Drill = {
  id: number
  subscription_id: number
  /** The backup that was tested; null once retention removed it. */
  backup_id: number | null
  status: DrillStatus
  started_at: string
  finished_at: string | null
  checked: DrillChecked
  error: string | null
}

/** What the restore tests say about a subscription (worst first in the overview). */
export type DrillState = "failed" | "untested" | "ok"

/** A backup plan that covers a subscription. */
export type DrillPlanRef = { id: number; name: string }

/** One row of the restore test overview (admin and staff): a subscription with a backup. */
export type DrillOverview = {
  subscription_id: number
  domain: string
  /** `untested` also covers "tested, but not passed for two weeks" and "never tested". */
  state: DrillState
  /** The last finished test; null when none finished yet. */
  last_status: "ok" | "failed" | null
  last_finished_at: string | null
  checked: DrillChecked | null
  error: string | null
  running: boolean
  /** Enabled backup plans that back the subscription up. */
  plans: DrillPlanRef[]
  /** The subscription has an enabled schedule of its own. */
  own_schedule: boolean
}
