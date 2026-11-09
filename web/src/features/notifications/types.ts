export type NotificationKind =
  | "subscription.expiring"
  | "subscription.expired"
  | "backup.failed"
  | "backup_plan.failed"
  | "deployment.failed"
  | "subscription.provision_failed"
  | "certificate.renew_failed"

export type Notification = {
  id: number
  created_at: string
  /** A known kind, or a newer one this UI shows generically. */
  kind: NotificationKind | (string & {})
  subscription_id: number | null
  /** Usually the domain. */
  label: string
  detail: {
    ends_at?: string
    days_left?: number
    deployment_id?: number
    error?: string
  }
  read_at: string | null
}

export type NotificationList = {
  items: Notification[]
  /** Unread in total, not only in `items`. */
  unread: number
}
