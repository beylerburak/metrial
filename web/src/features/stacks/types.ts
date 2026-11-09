import type { AppStatus, EnvVar } from "@/features/apps"

export type StackSource = "raw" | "git"

export type ServiceInfo = {
  name: string
  image: string
  ports: number[]
  depends_on: string[]
  healthcheck: boolean
  memory_mb: number | null
  /** Restart policy as in the compose file; `on-failure` when none is set. */
  restart?: string
  /** No `restart:` key: the default policy applies. */
  restart_default?: boolean
  /** Container tier the service needs (`standard`, `extended`, `trusted`). */
  tier?: string
}

export type ServiceView = ServiceInfo & { status: AppStatus | null }

export type RouteView = {
  domain_id: number
  domain: string
  /** `/` (the whole domain) or a path prefix like `/api/`. */
  path: string
  strip_prefix: boolean
  service: string
  container_port: number
  port: number
  upstream: string
}

export type Stack = {
  id: number
  subscription_id: number
  name: string
  source: StackSource
  site: { domain_id: number; domain: string } | null
  file: string
  yaml: string | null
  env: EnvVar[]
  running: boolean
  redeploy_on_deploy: boolean
  folder: string
  services: ServiceView[]
  routes: RouteView[]
  warnings: string[]
  error: string | null
  pod: AppStatus | null
  containers_available: boolean
  /** Container tier the stack needs; null while the file cannot be translated. */
  tier: string | null
  /** Rootful Podman (`x-metrial: {rootful: true}`, trusted only). */
  rootful: boolean
  /** The subscription's container tier (the ceiling). */
  container_tier: string
  created_at: string
  updated_at: string
}

/** Exactly one of `yaml` / `domain_id`. */
export type StackSourceInput = {
  yaml?: string
  domain_id?: number
  file?: string
}

export type NewStack = StackSourceInput & {
  name: string
  env?: EnvVar[]
  start?: boolean
  redeploy_on_deploy?: boolean
}

export type StackCheckRequest = StackSourceInput & {
  name?: string
  env?: EnvVar[]
}

export type StackCheck = {
  services: ServiceInfo[]
  warnings: string[]
  /** Container tier the file needs. */
  tier: string
  /** The subscription's container tier. */
  container_tier: string
}

export type StackChange = StackSourceInput & {
  env?: EnvVar[]
  redeploy_on_deploy?: boolean
}

export type StackVerb = "up" | "down" | "restart" | "pull" | "rebuild"

export type NewRoute = {
  domain_id: number
  service: string
  port: number
  path?: string
  strip_prefix?: boolean
}

export type StackLogs = {
  stack: string
  service: string | null
  lines: string[]
}
