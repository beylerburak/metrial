import type { T } from "./describe"
import { hostOf, memoryText, shortImage } from "./describe"
import type { MapNode } from "../types"

export type DetailRow = { label: string; value: string; plain?: boolean }

function runtimeName(node: MapNode, t: T): string | null {
  switch (node.runtime) {
    case "php":
      return node.tech === "wordpress" ? t.wordpress : t.php
    case "static":
      return t.staticFiles
    case "node":
      return t.nodeJs
    case "container":
      return t.container
    case "stack":
      return t.inspector.stackRuntime
    default:
      return null
  }
}

function certificateName(node: MapNode, t: T): string | null {
  switch (node.https) {
    case "letsencrypt":
      return t.inspector.letsEncrypt
    case "custom":
      return t.inspector.customCertificate
    case "selfsigned":
      return t.selfSigned
    case "none":
      return t.noCertificate
    default:
      return null
  }
}

/** The label/value rows of a node: only the facts it has. `plain` values are not identifiers. */
export function detailsOf(node: MapNode, t: T): DetailRow[] {
  const l = t.inspector.labels
  const rows: (DetailRow | null)[] = []
  const add = (
    label: string,
    value: string | null | undefined,
    plain = false
  ) => rows.push(value ? { label, value, plain } : null)

  switch (node.kind) {
    case "domain":
      add(l.runtime, runtimeName(node, t), true)
      add(l.phpVersion, node.runtime === "php" ? node.version : null)
      add(l.stack, node.stack?.name, true)
      add(l.certificate, certificateName(node, t), true)
      break
    case "redirect":
      add(
        l.redirect,
        node.redirect
          ? `${node.redirect.code} → ${hostOf(node.redirect.url)}`
          : null
      )
      add(l.certificate, certificateName(node, t), true)
      break
    case "app":
    case "process":
      add(l.runtime, runtimeName(node, t), true)
      add(l.ports, node.ports.map((p) => `:${p}`).join(", "))
      add(l.image, node.image ? shortImage(node.image) : null)
      add(l.memory, memoryText(node, t))
      add(l.volumes, node.volumes.join(", "))
      break
    case "service":
      add(l.image, node.image ? shortImage(node.image) : null)
      add(l.ports, node.ports.map((p) => `:${p}`).join(", "))
      add(l.memory, memoryText(node, t))
      add(l.volumes, node.volumes.join(", "))
      add(l.stack, node.stack?.name, true)
      break
    case "mail":
      add(l.mailboxes, node.count != null ? String(node.count) : null)
      break
    case "cron":
      add(l.jobs, node.count != null ? String(node.count) : null)
      break
    case "database":
      break
  }
  return rows.filter((r): r is DetailRow => r !== null)
}
