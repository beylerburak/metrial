import { readInt, readString } from "@/lib/form-data"

import type { NewPlan } from "../types"

export const MB_PER_GB = 1024

/** What a new plan starts with; mirrors the core's `NewPlan::named` (PHP: the server's newest). */
export const PLAN_DEFAULTS: Omit<NewPlan, "name" | "php_version"> = {
  disk_mb: 10240,
  traffic_mb: 102400,
  max_domains: 10,
  max_databases: 10,
  max_mailboxes: 50,
  cpu_percent: 100,
  memory_mb: 1024,
  tasks_max: 512,
  shell_access: "sftp",
  backup_max_count: 0,
  backup_max_mb: 0,
  container_tier: "standard",
}

function readGigabytesAsMegabytes(form: FormData, name: string): number {
  return Math.round(Number.parseFloat(readString(form, name)) * MB_PER_GB)
}

/** Maps the plan form (sizes in GB) to the API payload (sizes in MB). */
export function toNewPlan(form: FormData): NewPlan {
  return {
    name: readString(form, "name"),
    disk_mb: readGigabytesAsMegabytes(form, "disk_gb"),
    traffic_mb: readGigabytesAsMegabytes(form, "traffic_gb"),
    max_domains: readInt(form, "max_domains"),
    max_databases: readInt(form, "max_databases"),
    max_mailboxes: readInt(form, "max_mailboxes"),
    php_version: readString(form, "php_version"),
    cpu_percent: readInt(form, "cpu_percent"),
    memory_mb: readInt(form, "memory_mb"),
    tasks_max: readInt(form, "tasks_max"),
    backup_max_count: readInt(form, "backup_max_count"),
    backup_max_mb: readInt(form, "backup_max_mb"),
    shell_access: readString(form, "shell_access") as NewPlan["shell_access"],
    container_tier: (readString(form, "container_tier") ||
      "standard") as NewPlan["container_tier"],
  }
}

/** Form value in GB for a size in MB, at most two decimals. */
export function toGigabytes(mb: number): number {
  return Math.round((mb / MB_PER_GB) * 100) / 100
}
