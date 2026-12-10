import type { AppStatus } from "@/features/apps"
import type { Tech } from "@/components/shared/flow-map"

/** Mirror of `src/core/sitemap/types.rs`. */
export type MapNodeKind =
  | "domain"
  | "redirect"
  | "app"
  | "process"
  | "service"
  | "database"
  | "mail"
  | "cron"

export type MapEdgeKind =
  "route" | "uses" | "depends" | "alias" | "redirect" | "mail"

export type MapHttps = "letsencrypt" | "custom" | "selfsigned" | "none"

export type MapNode = {
  /** `domain:<id>`, `app:<domain id>`, `process:<domain id>:<name>`, `service:<stack id>:<name>`, `database:<id>`, `mail:<domain id>`, `cron`. */
  id: string
  kind: MapNodeKind
  name: string
  /** Domain id (domain, redirect, app, process, mail), stack id (service), database id. */
  ref_id: number | null
  /** Domain: static, php, node, container, stack; app and process: node or container. */
  runtime: "static" | "php" | "node" | "container" | "stack" | null
  tech: Tech | null
  /** PHP version of a php domain; image tag of a service or container. */
  version: string | null
  image: string | null
  ports: number[]
  status: AppStatus | null
  /** Configured memory limit in MiB. */
  memory_mb: number | null
  https: MapHttps | null
  redirect: { code: number; url: string } | null
  suspended: boolean
  volumes: string[]
  stack: { id: number; name: string } | null
  /** Mail: mailboxes; cron: jobs. */
  count: number | null
}

export type MapEdge = {
  from: string
  to: string
  kind: MapEdgeKind
  /** Route: the path prefix (`/`, `/api/`, `= /health`); otherwise null. */
  path: string | null
  /** What proves a uses/depends link; empty for customers. */
  via: string[]
}

export type SiteMap = {
  subscription_id: number
  nodes: MapNode[]
  edges: MapEdge[]
}
