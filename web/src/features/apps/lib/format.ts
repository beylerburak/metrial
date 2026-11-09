import type { AppStatus } from "../types"

/** `2d 3h`, `3h 12m`, `5m 10s`, `42s`. */
export function formatUptime(secs: number): string {
  const d = Math.floor(secs / 86400)
  const h = Math.floor((secs % 86400) / 3600)
  const m = Math.floor((secs % 3600) / 60)
  const s = secs % 60
  if (d > 0) return `${d}d ${h}h`
  if (h > 0) return `${h}h ${m}m`
  if (m > 0) return `${m}m ${s}s`
  return `${s}s`
}

export function formatMemory(bytes: number): string {
  const mb = bytes / (1024 * 1024)
  return mb >= 1024 ? `${(mb / 1024).toFixed(1)} GB` : `${Math.round(mb)} MB`
}

/** Key into `messages.states` for a status. */
export function stateKey(status: AppStatus): string {
  if (!status.installed) return "notInstalled"
  if (!status.live) return "installed"
  return status.state
}

export type StateTone = "success" | "info" | "danger" | "neutral"

export function stateTone(status: AppStatus): StateTone {
  if (!status.installed || !status.live) return "neutral"
  switch (status.state) {
    case "active":
      return "success"
    case "failed":
      return "danger"
    case "activating":
    case "deactivating":
    case "reloading":
      return "info"
    default:
      return "neutral"
  }
}
