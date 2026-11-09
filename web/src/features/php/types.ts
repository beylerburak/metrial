export type PhpSettings = {
  memory_limit: string
  upload_max_filesize: string
  post_max_size: string
  /** Seconds. */
  max_execution_time: number
  max_input_vars: number
  display_errors: boolean
  opcache: boolean
  timezone: string
  additional: Record<string, string>
  /** Envelope sender of PHP mail(); `null`/absent = automatic. */
  mail_from?: string | null
}

export type PhpView = {
  subscription_id: number
  enabled: boolean
  version: string
  plan_version: string
  /** Installed PHP-FPM versions; empty when none were detected. */
  installed: string[]
  settings: PhpSettings
  /** `settings.additional` as `key = value` lines. */
  directives: string
  allowed_directives: string[]
  /** The envelope sender PHP mail() uses now (the chosen one, or the automatic one). */
  mail_sender: string
}

export type PhpUpdate = {
  enabled?: boolean
  version?: string
  settings?: Omit<PhpSettings, "additional">
  directives?: string
}
