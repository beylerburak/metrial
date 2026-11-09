export type Runtime = "static" | "php" | "node" | "container"

/** Runtimes that run a long-lived app (status, controls, logs). */
export const isApp = (runtime: Runtime): boolean =>
  runtime === "node" || runtime === "container"

export type ContainerSource = "build" | "image"

export type ContainerVolume = { name: string; path: string; target: string }

export type ContainerSettings = {
  source: ContainerSource
  /** Normalized registry reference for source `image`; empty for `build`. */
  image: string
  /** Build context relative to the subscription home (empty = the site's document root). */
  context: string
  /** Relative to the context. */
  dockerfile: string
  /** Port the app listens on inside the container (it gets `$PORT`). */
  container_port: number
  volumes: ContainerVolume[]
  /** Per-site memory limit in MiB; null = only the subscription limit. */
  memory_mb: number | null
  /** Capabilities added on top of Podman's defaults. */
  cap_add: string[]
  /** Host devices, `HOST[:CONTAINER[:PERMS]]`. */
  devices: string[]
  /** `/proc` and `/sys` unmasked. */
  unmask: boolean
  /** Container tier these settings need. */
  tier: string
}

export type ContainerChange = {
  source?: ContainerSource
  image?: string
  context?: string
  dockerfile?: string
  container_port?: number
  volumes?: { name: string; path?: string; target: string }[]
  memory_mb?: number | null
  cap_add?: string[]
  devices?: string[]
  unmask?: boolean
}

/** How paths map to files: `clean_urls` also tries `$uri.html`, `spa` falls back to /index.html. */
export type UrlMode = "files" | "clean_urls" | "spa"

export type AssetCache = "off" | "sensible"

export type ResponseHeader = { name: string; value: string }

export type EnvVar = {
  key: string
  /** `null` for a secret in a view; in a change, `null` keeps the stored value. */
  value: string | null
  secret: boolean
}

export type AppStatus = {
  installed: boolean
  /** systemd ActiveState (`active`, `inactive`, `failed`, ...); `unknown` without systemd. */
  state: string
  sub_state: string
  pid: number | null
  memory_bytes: number | null
  uptime_secs: number | null
  restarts: number
  /** Whether systemd was asked (false in dev mode). */
  live: boolean
}

export type AppStack = {
  stack_id: number
  stack: string
  service: string
  container_port: number
  /** Path-prefix routes of the domain to other service ports (`/api/` -> api). */
  paths: number
}

export type App = {
  domain_id: number
  domain: string
  subscription_id: number
  kind: string
  runtime: Runtime
  configured: boolean
  command: string
  workdir: string
  /** Document root relative to the home (a container's default build context). */
  docroot: string
  env: EnvVar[]
  port: number | null
  upstream: string | null
  static_fallback: boolean
  restart_on_deploy: boolean
  /** node: per-site memory limit in MiB; null = only the subscription limit. */
  memory_mb: number | null
  /** Desired state (start/stop). */
  running: boolean
  url_mode: UrlMode
  headers: ResponseHeader[]
  asset_cache: AssetCache
  /** Header names a site may set. */
  header_names: string[]
  php_available: boolean
  /** Podman is installed on the server. */
  containers_available: boolean
  /** The subscription's container tier: the ceiling for the container settings. */
  container_tier: string
  container: ContainerSettings | null
  /** Set when a compose stack serves this domain (the runtime settings do not apply). */
  stack: AppStack | null
  status: AppStatus | null
  updated_at: string | null
  /** Extra processes of a Node.js site (workers, a second server behind a path). */
  processes: ProcessView[]
}

export type ProcessRoute = {
  /**
   * URL path: a prefix (`/api/`; `/api` also serves `/api/...` but not `/apiary`), or with
   * `exact` only that path (`/health`). The server also reads `= /health` as exact.
   */
  path: string
  /** Strip the prefix before proxying. Not for exact routes. */
  strip_prefix: boolean
  /** Only this exact path (nginx `location = /health`). */
  exact?: boolean
}

export type ProcessView = {
  name: string
  command: string
  workdir: string
  /** The process's own variables (added to the site's); secret values are `null`. */
  env: EnvVar[]
  port: number | null
  upstream: string | null
  /** Desired state (start/stop). */
  running: boolean
  routes: ProcessRoute[]
  /** systemd unit, `metrial-app-<domain>-<name>.service`. */
  unit: string
  status: AppStatus | null
}

export type ProcessChange = {
  command?: string
  workdir?: string
  env?: EnvVar[]
  /** Give the process its own port ($PORT); needed for routes. */
  port?: boolean
  routes?: ProcessRoute[]
}

export type RuntimeChange = {
  runtime?: Runtime
  command?: string
  workdir?: string
  container?: ContainerChange
  env?: EnvVar[]
  static_fallback?: boolean
  restart_on_deploy?: boolean
  /** node: per-site memory limit in MiB; null clears. */
  memory_mb?: number | null
  url_mode?: UrlMode
  /** Replaces all response headers. */
  headers?: ResponseHeader[]
  asset_cache?: AssetCache
}

export type AppLogs = {
  domain: string
  lines: string[]
}
