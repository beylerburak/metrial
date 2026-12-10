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
  | "disk.near_quota"
  | "uptime.down"
  | "backup.stale"
  | "dns.not_here"
  | "backup.drill_failed"
  | "backup.untested"
  | "monitor.firing"

export type Severity = "critical" | "warning"

/** The subscription tab that shows or fixes an item (`overview` = no tab). */
export type AttentionTab =
  "overview" | "domains" | "deploy" | "backups" | "observability"

export type Attention = {
  /** A known kind, or a newer one this UI shows generically. */
  kind: AttentionKind | (string & {})
  severity: Severity
  /** Domain or subscription it is about. */
  label: string
  subscription_id: number | null
  /** The subscription's own domain; null for failed provisioning. */
  subscription_domain: string | null
  /** The domain the item is about, when it is about one. */
  domain: string | null
  tab: AttentionTab | (string & {})
  domain_id: number | null
  deployment_id: number | null
  notification_id: number | null
  at: string | null
  days_left: number | null
  /** Disk use against the plan limit (`disk.near_quota`). */
  percent: number | null
  error: string | null
  /** The alert that fires (`monitor.firing`). */
  monitor: MonitorFacts | null
}

/** A firing threshold alert: its rule and the value that made it fire. */
export type MonitorFacts = {
  metric:
    | "cpu_percent"
    | "memory_percent"
    | "disk_percent"
    | "http_5xx_percent"
    | "uptime_down_minutes"
    | (string & {})
  threshold: number
  duration_minutes: number
  value: number | null
}

export type AttentionCounts = { critical: number; warning: number }

/** `GET /api/attention` (admin and staff). */
export type AttentionResponse = {
  items: Attention[]
  counts: AttentionCounts
}
