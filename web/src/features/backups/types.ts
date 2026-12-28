export type BackupMode = "incremental" | "archive"
export type BackupContent = {
  files: boolean
  databases: boolean
  mail: boolean
}
export type BackupStats = {
  files: number
  /** Bytes read from the source. */
  bytes: number
  /** Bytes uploaded in this run (incremental). */
  bytes_added: number
  blobs_new: number
  packs: number
}

export type Backup = {
  id: number
  subscription_id: number
  domain: string
  status: string
  /** Legacy (`local` | `s3`); the destination replaces it. */
  target?: string
  size_bytes: number
  created_at: string
  destination_id?: number | null
  destination_name?: string | null
  /** The server backup plan that made it; customers cannot delete such a backup. */
  plan_id?: number | null
  mode?: BackupMode
  /** Snapshot id in the repository (incremental). */
  snapshot?: string | null
  content?: BackupContent
  stats?: BackupStats | null
  error?: string | null
  /** A succeeded backup that left unreadable paths out: "N unreadable path(s) skipped: ...". */
  warning?: string | null
  manifest?: {
    /** Database entries of the manifest (`{name, engine, ...}`). */
    databases?: { name: string; engine?: string }[]
    mailboxes?: string[]
  } | null
}

export type BackupQuota = {
  subscription_id: number
  used_count: number
  used_bytes: number
  /** 0 = unlimited. */
  max_count: number
  /** 0 = unlimited. */
  max_mb: number
}

export type Frequency = "hourly" | "daily" | "weekly" | "monthly"

export type Schedule = {
  scope: number
  enabled: boolean
  frequency: Frequency
  /** Legacy; never sent. */
  target?: string
  hour: number
  minute: number
  /** ISO weekday, 1 = Monday .. 7. */
  weekday: number
  /** 1..28. */
  day_of_month: number
  /** null = built-in Local storage. */
  destination_id: number | null
  mode: BackupMode
  content: BackupContent
  keep_last: number
  keep_daily: number
  keep_weekly: number
  keep_monthly: number
  excludes: string[]
}

export type SubscriptionOption = {
  id: number
  name: string | null
  domain: string
}

export type Restored = {
  backup_id: number
  subscription_id: number
  databases: { name: string; password: string | null }[]
}

export type RestoreMode = "files" | "database" | "mail" | "full"

export type RecoveryKey = {
  destination: string
  location: string
  password: string
}

export type DestinationKind = "local" | "s3" | "gdrive"
export type DestinationStatus = "ok" | "needs_reconnect" | "error"

export type Destination = {
  id: number
  name: string
  kind: DestinationKind
  /** null = admin destination. */
  customer_id: number | null
  customer_access: boolean
  builtin: boolean
  /** Google Drive: path below the parent folder ("" = directly in the picked folder). */
  folder: string | null
  /** Google Drive: the folder picked with the Google Picker; null = My Drive's root. */
  folder_id?: string | null
  folder_name?: string | null
  status: DestinationStatus
  status_message: string | null
  /** Drive account (e-mail). */
  account: string | null
  settings: {
    path?: string
    endpoint?: string
    bucket?: string
    prefix?: string
    region?: string
    from_env?: boolean
  }
  editable: boolean
  created_at: string
  updated_at: string
}

export type S3Input = {
  endpoint: string
  bucket: string
  prefix?: string
  region?: string
  access_key: string
  /** Omit on update to keep the stored key. */
  secret_key?: string
}

export type DestinationCreate = {
  name: string
  kind: "local" | "s3"
  customer_access?: boolean
  path?: string
  s3?: S3Input
}

export type DestinationUpdate = {
  name?: string
  customer_access?: boolean
  folder?: string
  /** Google Drive: a folder picked with the Google Picker; "" = back to My Drive's root. */
  folder_id?: string
  path?: string
  s3?: Partial<S3Input>
}

export type DestinationTest = { ok: boolean; message: string; account?: string }

export type GoogleStatus = {
  configured: boolean
  redirect_uri: string
  /** The Picker's browser API key and app ID are set (a Drive folder can be chosen). */
  picker?: boolean
}

/** Short-lived token for the Google Picker of one Drive destination. */
export type PickerToken = {
  access_token: string
  api_key: string
  app_id: string
}

export type GoogleConnect = {
  name?: string
  folder?: string
  customer_access?: boolean
  /** Set to reconnect an existing destination. */
  destination_id?: number
  return_to: string
}
