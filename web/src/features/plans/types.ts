import type { PlanContainerTier } from "@/features/container-tiers"

export type Plan = {
  id: number
  name: string
  disk_mb: number
  traffic_mb: number
  max_domains: number
  max_databases: number
  max_mailboxes: number
  php_version: string
  /** Slice limits of each subscription (cron jobs, apps); 0 = unlimited. */
  cpu_percent: number
  memory_mb: number
  tasks_max: number
  shell_access: "none" | "sftp" | "ssh"
  /** Local backups per subscription; 0 = unlimited. */
  backup_max_count: number
  /** Total MB of local backups per subscription; 0 = unlimited. */
  backup_max_mb: number
  /** Container capability tier of the plan's subscriptions. */
  container_tier: PlanContainerTier
  created_at: string
}

export type NewPlan = Omit<Plan, "id" | "created_at">

/** `GET /api/php/versions`: PHP-FPM versions installed on the server. */
export type PhpVersions = {
  /** Newest first; empty when none could be detected. */
  installed: string[]
  /** The newest installed version. */
  default: string | null
}
