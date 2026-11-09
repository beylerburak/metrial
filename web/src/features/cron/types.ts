export type CronRun = {
  started_at: string
  finished_at: string | null
  duration_ms: number | null
  /** `0` on success; `null` when killed, timed out or still running. */
  exit_code: number | null
  /** `success`, `exit-code`, `timeout`, `signal`, `running`, ... */
  result: string
  output: string
}

export type CronJob = {
  id: number
  subscription_id: number
  schedule: string
  command: string
  timeout_secs: number
  enabled: boolean
  created_at: string
  updated_at: string
  /** English description from the server (CLI/MCP); the UI describes locally. */
  description: string
  last_run: CronRun | null
}

export type NewCronJob = {
  schedule: string
  command: string
  timeout_secs?: number
  enabled?: boolean
}

export type CronChanges = Partial<NewCronJob>
