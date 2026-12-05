export type SiteRuntime = "static" | "php" | "node"

/** The git deploy of one site (domain). */
export type SiteGit = {
  domain_id: number
  domain: string
  subscription_id: number
  source_id: number
  url: string
  branch: string
  /** Folder of the repository this site is built from; `""` = the repository root. */
  subdir: string
  /** Extra repository paths that also trigger this site on a push (shared packages). */
  watch_paths: string[]
  /** Paths kept across releases, relative to the deployed tree. */
  shared_paths: string[]
  /** Deploy on a webhook push. */
  auto_deploy: boolean
  keep_releases: number
  /** Public half of the deploy key of this subscription and repository. */
  public_key: string | null
  /** Webhook endpoint path on this panel (one per subscription and repository). */
  webhook_path: string
  /** Absolute webhook URL when the server knows its public address. */
  webhook_url: string | null
  /** Other domains of the subscription that use this repository (same key and webhook). */
  shared_with: string[]
  /** `node`: the publish directory is the folder the app runs in. */
  runtime: SiteRuntime
  /** Where the release goes live, relative to the home (e.g. `httpdocs`). */
  docroot: string | null
  live_deployment_id: number | null
  /** Newest deployment of this site. */
  last_deployment: Deployment | null
  created_at: string
  build: BuildSettings
  /** Workspace package folders the live release depends on; `null` = not a workspace package (watch paths decide). */
  workspace_deps: string[] | null
  /** What the last webhook push did to this site; the reason is server text (English). */
  last_push: LastPush | null
}

export type LastPush = {
  at: string
  deployed: boolean
  reason: string
}

/** `PUT /domains/:id/git`. */
export type SiteGitInput = {
  url: string
  branch?: string
  subdir?: string
  watch_paths?: string[]
  shared_paths?: string[]
  auto_deploy?: boolean
  keep_releases?: number
}

export type BuildVariable = {
  key: string
  /** `null` for secrets: the server never returns their values. */
  value: string | null
  secret: boolean
}

export type BuildSettings = {
  /** `null`: no build, the repository is published as it is. */
  command: string | null
  /** Folder of the repository published into the docroot (`.` = all of it); the app's working directory for node. */
  publish_dir: string
  env: BuildVariable[]
}

/** What `PUT .../git/build` takes; a variable without `value` keeps its stored value. */
export type BuildSettingsInput = {
  command: string | null
  publish_dir: string
  env: { key: string; value?: string; secret: boolean }[]
}

export type BuildDetection = {
  source: "working_copy" | "remote"
  framework: string
  label: string
  build_command: string | null
  publish_dir: string
  /** `code` is stable (translated in the UI), `text` is the English fallback. */
  notes: { code: string; text: string }[]
}

export type DeploymentStatus = "queued" | "running" | "succeeded" | "failed"

export type DeploymentTrigger = "manual" | "webhook"

export type DeploymentKind = "deploy" | "rollback"

export type Deployment = {
  id: number
  subscription_id: number
  domain_id: number
  domain: string
  trigger: DeploymentTrigger
  kind: DeploymentKind
  status: DeploymentStatus
  commit_sha: string | null
  commit_message: string | null
  /** Rollback: the deployment whose release was made live again. */
  release_of: number | null
  /** Its release folder still exists, so it can be made live again. */
  release_kept: boolean
  /** This deployment's release is the live one. */
  live: boolean
  /** Server-computed: its release can be made live again. */
  can_rollback: boolean
  created_at: string
  started_at: string | null
  finished_at: string | null
  /** 1 = next; only while queued and waiting for a build slot. */
  queue_position: number | null
  queue_reason: "slots" | "subscription" | "group" | "memory" | "queue" | null
  queue_need_mb: number | null
  queue_free_mb: number | null
  /** Memory the build's unit used at its peak and its cap (MiB). */
  build_peak_mb: number | null
  build_memory_mb: number | null
  /** The build ran out of memory. */
  build_oom: boolean
  /** Webhook deployments: why this site was built (server text, English). */
  trigger_reason: string | null
}

export type DeploymentDetail = Deployment & { log: string }

export type EnvVariable = BuildVariable

/** `PUT /subscriptions/:id/env`; a variable without `value` keeps its stored secret. */
export type EnvInput = { key: string; value?: string; secret: boolean }

export type SubscriptionEnv = { env: EnvVariable[] }

export type SubscriptionEnvResult = SubscriptionEnv & {
  /** Node apps restarted to pick the change up. */
  restarted: string[]
}
