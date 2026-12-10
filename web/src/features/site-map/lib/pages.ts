import type { T } from "./describe"
import type { MapNode } from "../types"

/** The subscription tab (and what to open there) that manages a node. */
export function pageOf(node: MapNode): Record<string, string> {
  const ref = String(node.ref_id ?? "")
  switch (node.kind) {
    case "domain":
    case "redirect":
      return { tab: "domains" }
    case "app":
    case "process":
      return { tab: "domains", runtime: ref }
    case "service":
      return { tab: "domains", stack: ref }
    case "database":
      return { tab: "databases" }
    case "mail":
      return { tab: "mail" }
    case "cron":
      return { tab: "cron" }
  }
}

/** "Open in Domains", "Open in Databases", ... */
export function openLabelOf(node: MapNode, t: T): string {
  const o = t.inspector.openIn
  switch (pageOf(node).tab) {
    case "databases":
      return o.databases
    case "mail":
      return o.mail
    case "cron":
      return o.cron
    default:
      return o.domains
  }
}
