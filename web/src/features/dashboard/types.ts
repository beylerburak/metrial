import type { Attention } from "@/features/attention"

export type ChecklistStepId =
  | "offsite_backup"
  | "backup_plan"
  | "notification_channel"
  | "admin_2fa"
  | "panel_https"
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
    /** Use% as `df` shows it: used / (used + available), rounded up. */
    percent: number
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
