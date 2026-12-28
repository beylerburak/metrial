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

/** The figure a project counts towards on the summary; every project is in exactly one. */
export const PROJECT_GROUPS = [
  "live",
  "deploying",
  "attention",
  "suspended",
] as const

export type ProjectGroup = (typeof PROJECT_GROUPS)[number]

export function projectGroup(p: ProjectRow): ProjectGroup {
  switch (projectState(p)) {
    case null:
      return "live"
    case "deploying":
      return "deploying"
    case "suspended":
      return "suspended"
    default:
      return "attention"
  }
}
