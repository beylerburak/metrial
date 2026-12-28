import type { Attention, AttentionCounts } from "@/features/attention"
import type { DeploymentStatus } from "@/features/git-deploy"

export type SubscriptionStatus = "active" | "suspended"

export type SuspendReason = "manual" | "expired"

/** What the UI shows: a suspension because the term ended reads as "expired". */
export type DisplayStatus = "active" | "suspended" | "expired"

export type Subscription = {
  id: number
  /** Null = the operator's own project. */
  customer_id: number | null
  customer_name: string | null
  /** Null = no plan: the limits are the project's own. */
  plan_id: number | null
  plan_name: string | null
  /** What an own project goes by; null = its domain. */
  name: string | null
  /** Names the home folder and never changes; a named project's is private. Show `projectName`. */
  domain: string
  /** The public domain of the main site; null while it has none. */
  address: string | null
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
  /** The project does not exist for staff. */
  admin_only: boolean
  /** Open attention items by worst severity; only on the subscriptions list. */
  attention?: AttentionCounts
}

/** A row of `GET /projects`: also where it deploys from, its last deployment and its limits. */
export type ProjectRow = Subscription & {
  /** The main site's repository, else the first site's that has one. */
  git_url: string | null
  git_branch: string | null
  deployment_status: DeploymentStatus | null
  deployed_at: string | null
  /** The limits that apply; `0` = unlimited. */
  memory_mb: number
  cpu_percent: number
}

/** A project's own limits; null = the plan's, else unlimited; `0` = unlimited. */
export type OwnLimits = {
  memory_mb: number | null
  /** 100 = one core. */
  cpu_percent: number | null
  disk_mb: number | null
  tasks_max: number | null
}

/** What a new project publishes; decides what it starts with. */
export type ProjectKind = "container" | "web" | "php"

/** Optional parts of an own project; the server sends them in the order they show. */
export type FeatureKey =
  "php" | "databases" | "mail" | "cron" | "terminal" | "backups"

export type ProjectFeature = {
  key: FeatureKey
  shown: boolean
  /** In use: always shown. */
  in_use: boolean
}

/** What the own view's create form collects. */
export type OwnProjectInput = {
  admin_only?: boolean
  name: string
  /** Empty = added later. */
  domain: string
  kind: ProjectKind
  git: { url: string; branch?: string } | null
}

/** `PUT /projects/:id/container-tier`; `plan` clears the subscription's own tier. */
export type ContainerTierChoice = "plan" | "standard" | "extended" | "trusted"

export type NewSubscription = Pick<
  Subscription,
  "customer_id" | "plan_id" | "domain"
> & {
  /** Only for an own project; its domain may then be empty. */
  name?: string
  admin_only?: boolean
  php_enabled?: boolean
  starts_at?: string
  ends_at?: string | null
  /** Only for an own project; left out = all. */
  features?: FeatureKey[]
}

/** `PATCH /projects/:id`; `ends_at: null` removes the end date. */
export type SubscriptionChanges = Partial<
  Pick<
    Subscription,
    "name" | "customer_id" | "plan_id" | "starts_at" | "ends_at"
  >
>

/** The limits that apply (own, else the plan's); `0` = unlimited. */
export type PlanLimits = {
  disk_mb: number
  traffic_mb: number
  max_domains: number
  max_databases: number
  max_mailboxes: number
  memory_mb: number
  cpu_percent: number
  php_version: string
}

export type SubscriptionDetail = Subscription & {
  plan: PlanLimits
  own_limits: OwnLimits
  php_version: string
  /** Document root as configured on the server. */
  docroot: string
  features: ProjectFeature[]
}

export type SubscriptionStatusAction = "suspend" | "resume"

/** `GET /projects/:id/health`: "is it OK?" in one read. */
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

/** What stays in place when a subscription becomes `trusted` or admin only. */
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
