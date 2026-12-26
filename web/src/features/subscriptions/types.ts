import type { Attention, AttentionCounts } from "@/features/attention"

export type SubscriptionStatus = "active" | "suspended"

export type SuspendReason = "manual" | "expired"

/** What the UI shows: a suspension because the term ended reads as "expired". */
export type DisplayStatus = "active" | "suspended" | "expired"

export type Subscription = {
  id: number
  /** Null = owned by the platform (admin). */
  customer_id: number | null
  customer_name: string | null
  plan_id: number
  plan_name: string
  domain: string
  sys_user: string
  php_enabled: boolean
  status: SubscriptionStatus
  created_at: string
  /** First day of the term, `YYYY-MM-DD`. */
  starts_at: string
  /** Last day of the term, `YYYY-MM-DD`; null = no end. */
  ends_at: string | null
  suspend_reason: SuspendReason | null
  /** Free-form groups: lowercase letters, digits, `-`, `_`, `.`. */
  tags: string[]
  /** The subscription's own container tier; null = follows the plan. */
  container_tier: string | null
  /** The tier that applies: the subscription's, else the plan's. */
  container_tier_effective: string
  /** Open attention items by worst severity; only on the subscriptions list. */
  attention?: AttentionCounts
}

/** `PUT /subscriptions/:id/container-tier`; `plan` clears the subscription's own tier. */
export type ContainerTierChoice = "plan" | "standard" | "extended" | "trusted"

export type NewSubscription = Pick<
  Subscription,
  "customer_id" | "plan_id" | "domain"
> & { php_enabled?: boolean; starts_at?: string; ends_at?: string | null }

/** `PATCH /subscriptions/:id`; `ends_at: null` removes the end date. */
export type SubscriptionChanges = Partial<
  Pick<Subscription, "customer_id" | "plan_id" | "starts_at" | "ends_at">
>

export type PlanLimits = {
  disk_mb: number
  traffic_mb: number
  max_domains: number
  max_databases: number
  max_mailboxes: number
  php_version: string
}

export type SubscriptionDetail = Subscription & {
  plan: PlanLimits
  php_version: string
  /** Document root as configured on the server. */
  docroot: string
}

export type SubscriptionStatusAction = "suspend" | "resume"

/** `GET /subscriptions/:id/health`: "is it OK?" in one read. */
export type SubscriptionHealth = {
  status: SubscriptionStatus
  suspend_reason: SuspendReason | null
  certificate: {
    state: "valid" | "expiring" | "expired" | "selfsigned" | "none"
    days_left: number | null
    /** The main domain the certificate is for. */
    domain: string
  }
  last_backup: {
    at: string
    status: "succeeded" | "failed" | "running"
  } | null
  /** Only while an uptime check of the main domain is enabled. */
  uptime: {
    percent_7d: number | null
    up: boolean | null
    checked_at: string | null
  } | null
  disk: {
    /** Null until the home was measured once. */
    used_bytes: number | null
    /** Null = unlimited plan. */
    limit_bytes: number | null
    percent: number | null
    checked_at: string | null
  }
  /** Null while PHP is off. */
  php_version: string | null
  attention: Attention[]
}

/** What stays in place when a subscription becomes `trusted`. */
export type TrustedLeftover = {
  kind:
    | "ssh_keys"
    | "ssh_password"
    | "git"
    | "cron"
    | "apps"
    | "stacks"
    | "databases"
    | "mailboxes"
    | "deployments"
  items: string[]
}
