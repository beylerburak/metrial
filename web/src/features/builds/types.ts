/** `GET /domains/:id/build`; all memory values in MiB. */
export type SiteBuild = {
  domain_id: number
  domain: string
  /** The site's own setting; `null` = the server default applies. */
  memory_mb: number | null
  default_mb: number
  effective_mb: number
  plan_memory_mb: number | null
  learned_peak_mb: number | null
  expected_mb: number
}

export type QueueReason =
  "slots" | "subscription" | "group" | "memory" | "queue"

export type BuildLimits = {
  global: number
  per_subscription: number
  reserve_mb: number
  default_memory_mb: number
  total_mb: number
  available_mb: number
  cores: number
}

export type QueuedBuild = {
  id: number
  kind: "git" | "container"
  subscription_id: number
  domain_id: number
  domain: string
  deployment_id: number | null
  status: "queued" | "running"
  expected_mb: number
  cap_mb: number
  current_mb: number | null
  position: number | null
  reason: QueueReason | null
  need_mb: number | null
  free_mb: number | null
  created_at: string
  started_at: string | null
}

export type BuildsView = { limits: BuildLimits; builds: QueuedBuild[] }
