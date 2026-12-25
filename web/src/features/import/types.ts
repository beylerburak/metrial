export type SourceView = {
  id: number
  kind: "plesk"
  name: string
  host: string
  port: number
  username: string
  jump: string | null
  public_key: string
  pinned: boolean
  /** E.g. "Plesk 18.0.79.11". */
  server: string | null
  checked_at: string | null
  last_error: string | null
  discovered_at: string | null
  created_at: string
}

export type Connected = SourceView & { reachable: boolean }

export type NewSource = {
  kind?: "plesk"
  name?: string
  host: string
  port?: number
  username?: string
  /** `user@host[:port]`. */
  jump?: string
}

export type RunStatus = "queued" | "running" | "done" | "failed" | "cancelled"

export type DiscoveredSubscription = {
  /** The main domain. */
  key: string
  customer_login: string
  customer_name: string
  customer_email: string
  plan: string | null
  size_bytes: number
  databases: number
  mailboxes: number
  domains: number
  php_version: string | null
  active: boolean
  hosting: boolean
  /** Owned by the Plesk admin; imported as a platform-owned subscription. */
  admin_owned: boolean
  last_run: {
    id: number
    status: RunStatus
    subscription_id: number | null
  } | null
  imported: boolean
}

export type Discovery = {
  source_id: number
  server: string | null
  discovered_at: string | null
  subscriptions: DiscoveredSubscription[]
}

export type ImportOptions = {
  customer_id?: number | null
  plan_id?: number | null
  files?: boolean
  databases?: boolean
  mail?: boolean
}

export type PlanItem = {
  step: string
  action: "create" | "copy" | "set" | "rewrite" | "skip"
  label: string
  detail?: string | null
  /** Mailbox items: quota in MB (0 = unlimited) and where it came from. */
  quota_mb?: number | null
  quota_source?:
    "source" | "subscription_default" | "unlimited" | "plan_disk" | null
}

export type ImportPlan = {
  source_id: number
  key: string
  /** Send it back when starting: the run is held to this plan. */
  digest: string
  options: {
    customer_id: number | null
    plan_id: number | null
    files: boolean
    databases: boolean
    mail: boolean
  }
  customer: {
    /** "platform": the subscription is imported without a customer. */
    action: "use" | "create" | "platform"
    id: number | null
    name: string
    email: string
    company: string | null
    phone: string | null
    source_login: string
    reason: string
  }
  plan: {
    action: "use" | "create"
    id: number | null
    name: string
    disk_mb: number
    traffic_mb: number
    max_domains: number
    max_databases: number
    max_mailboxes: number
    php_version: string | null
  }
  php_version: string | null
  ends_at: string | null
  items: PlanItem[]
  conflicts: string[]
  warnings: string[]
  unsupported: string[]
  totals: {
    domains: number
    files_bytes: number
    databases: number
    databases_bytes: number
    mailboxes: number
    mail_bytes: number
    cron_jobs: number
  }
  resume_subscription: number | null
  ready: boolean
}

export type RunSummary = {
  id: number
  source_id: number
  source_key: string
  status: RunStatus
  cancel_requested: boolean
  customer_id: number | null
  subscription_id: number | null
  error: string | null
  actor: string
  created_at: string
  started_at: string | null
  finished_at: string | null
  steps_done: number
  steps_total: number
}

export type StepStatus = "pending" | "running" | "done" | "failed" | "skipped"

export type RunStep = {
  position: number
  key: string
  label: string
  status: StepStatus
  /** Newline separated lines. */
  log: string
  error: string | null
  started_at: string | null
  finished_at: string | null
}

export type ReachableAddress = {
  address: string
  scope: "public" | "tailscale" | "private"
  interface: string | null
}

export type Report = {
  subscription_id: number | null
  hosts_line: string
  /** Absent in reports of older runs. */
  hosts_names?: string[]
  hosts_addresses?: ReachableAddress[]
  public_ip_missing?: boolean
  mail_hostname_missing?: boolean
  dns: {
    name: string
    type: string
    value: string
    purpose: string
    optional: boolean
  }[]
  mail_clients: {
    domain: string
    host: string
    imap_port: number
    pop3_port: number
    smtps_port: number
    submission_port: number
    username: string
  }[]
  databases: { source: string; name: string; user: string; host: string }[]
  rewrites: string[]
  problems: string[]
  not_migrated: string[]
  next_steps: string[]
}

export type RunView = RunSummary & {
  options: ImportOptions
  plan: ImportPlan
  steps: RunStep[]
  report: Report | null
}

export type StartResult = {
  key: string
  run: RunView | null
  error: string | null
  /** Not started: the plan is no longer the one that was sent. */
  plan_changed: boolean
}
