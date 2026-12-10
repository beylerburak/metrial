export type ChecklistStepId =
  | "offsite_backup"
  | "backup_plan"
  | "notification_channel"
  | "admin_2fa"
  | "panel_https"
  | "mail_dns"
  | "security_check"

export type ChecklistStep = {
  id: ChecklistStepId
  /** null = unknown (nothing stored to tell). */
  done: boolean | null
  detail: string
  /** The web route that fixes it. */
  fix: string
}

export type SetupChecklist = { steps: ChecklistStep[] }

export type AttentionKind =
  | "subscription.expiring"
  | "subscription.expired"
  | "certificate.expiring"
  | "certificate.expired"
  | "certificate.renew_failed"
  | "deployment.failed"
  | "subscription.provision_failed"
  | "subscription.suspended"
  | "backup.failed"

export type Severity = "critical" | "warning"

export type Attention = {
  /** A known kind, or a newer one this UI shows generically. */
  kind: AttentionKind | (string & {})
  severity: Severity
  /** Domain or subscription it is about. */
  label: string
  subscription_id: number | null
  domain_id: number | null
  deployment_id: number | null
  notification_id: number | null
  at: string | null
  days_left: number | null
  error: string | null
}

export type Overview = {
  subscriptions: {
    total: number
    active: number
    suspended: number
    expired: number
    expiring: number
  }
  customers: number
  plans: number
  domains: number
  databases: number
  certificates: { total: number; expiring: number; failing: number }
  attention: Attention[]
}

export type ServiceState =
  | "active"
  | "inactive"
  | "failed"
  | "activating"
  | "deactivating"
  | "reloading"
  | "not_installed"
  | "unknown"

export type ServerStatus = {
  hostname: string
  os: string
  kernel: string
  uptime_seconds: number
  load: [number, number, number]
  cpus: number
  memory: {
    total_bytes: number
    available_bytes: number
    used_bytes: number
    swap_total_bytes: number
    swap_used_bytes: number
  }
  disks: {
    mount: string
    fs_type: string
    total_bytes: number
    used_bytes: number
    available_bytes: number
  }[]
  services: {
    name: string
    version: string | null
    state: ServiceState | (string & {})
  }[]
  panel: {
    version: string
    commit: string
    build_date: string
    pid: number
    rss_bytes: number
  }
}
