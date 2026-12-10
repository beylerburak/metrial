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
