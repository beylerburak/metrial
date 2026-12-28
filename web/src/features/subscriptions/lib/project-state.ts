import type { ProjectRow } from "../types"

export type ProjectState =
  "deploying" | "failed" | "critical" | "warning" | "suspended"

/** The one thing worth knowing about a project right now; null when all is well. */
export function projectState(p: ProjectRow): ProjectState | null {
  if (p.deployment_status === "queued" || p.deployment_status === "running") {
    return "deploying"
  }
  if (p.status !== "active") return "suspended"
  if (p.attention && p.attention.critical > 0) return "critical"
  if (p.deployment_status === "failed") return "failed"
  return p.attention && p.attention.warning > 0 ? "warning" : null
}

/** Where a project stands on the scoreboard; every project is in exactly one place. */
export const STANDINGS = ["inPlay", "warmingUp", "booked", "bench"] as const

export type Standing = (typeof STANDINGS)[number]

export function standing(p: ProjectRow): Standing {
  switch (projectState(p)) {
    case null:
      return "inPlay"
    case "deploying":
      return "warmingUp"
    case "suspended":
      return "bench"
    default:
      return "booked"
  }
}
