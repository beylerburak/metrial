import type { Deployment, DeploymentStatus } from "../types"

/** Queued and running deployments are still changing. */
export function isActive(status: DeploymentStatus): boolean {
  return status === "queued" || status === "running"
}

export function hasActive(deployments: Deployment[] | undefined): boolean {
  return deployments?.some((d) => isActive(d.status)) ?? false
}

export function shortSha(sha: string): string {
  return sha.slice(0, 7)
}

/** `45s`, `2m 05s`, `1h 02m`; empty when the deployment has not finished. */
export function formatDuration(
  startedAt: string | null,
  finishedAt: string | null
): string {
  if (!startedAt || !finishedAt) {
    return ""
  }
  const seconds = Math.max(
    0,
    Math.round((Date.parse(finishedAt) - Date.parse(startedAt)) / 1000)
  )
  if (seconds < 60) {
    return `${seconds}s`
  }
  const minutes = Math.floor(seconds / 60)
  if (minutes < 60) {
    return `${minutes}m ${String(seconds % 60).padStart(2, "0")}s`
  }
  return `${Math.floor(minutes / 60)}h ${String(minutes % 60).padStart(2, "0")}m`
}
