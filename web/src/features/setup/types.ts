/** Mirrors `src/core/setup/mod.rs` (`SetupStatus`) and its probes. */

export type StepKey =
  | "public_address"
  | "panel_address"
  | "mail_host"
  | "acme_email"
  | "defaults"
  | "customer"

export type StepStatus = "done" | "todo" | "skipped" | "unavailable"

export type SetupStep = {
  key: StepKey
  status: StepStatus
  /** The customer step can be left out without skipping. */
  optional: boolean
}

export type NetworkSource = "setting" | "env" | "interface" | "system" | "unset"
export type AddressState = "public" | "private" | "unknown"
export type DnsState = "points_here" | "elsewhere" | "missing" | "unknown"
export type PtrState =
  "match" | "mismatch" | "missing" | "private_ip" | "no_address" | "no_name"
export type AddressScope =
  "public" | "private" | "tailscale" | "loopback" | "link_local"

export type InterfaceAddress = {
  interface: string
  address: string
  scope: AddressScope
}

export type NameCheck = {
  name: string | null
  state: DnsState
  resolves_to: string[]
}

export type PublicStep = {
  ipv4: string | null
  ipv6: string | null
  ipv4_source: NetworkSource
  ipv6_source: NetworkSource
  /** Saved in the panel (not only detected). */
  saved: boolean
  state: AddressState
  interfaces: InterfaceAddress[]
  /** Only private interface addresses (NAT): offer the IP echo service. */
  only_private: boolean
  echo_url: string
}

export type CertSummary = {
  names: string[]
  /** Unix seconds. */
  expires_at: number
  issuer: string
}

export type PanelStep = {
  managed: boolean
  host: string | null
  aliases: string[]
  https: boolean
  tls: "none" | "certbot" | "store"
  certificate: CertSummary | null
  public_url: string | null
  dns: NameCheck
  suggested: string | null
  db_ui: DbUiStep
}

/** phpMyAdmin and pgweb: on the panel's origin (`host` null) or on a host of their own. */
export type DbUiStep = {
  host: string | null
  https: boolean
  certificate: CertSummary | null
  dns: NameCheck
}

export type PtrCheck = {
  ip: string | null
  state: PtrState
  names: string[]
}

export type MailStep = {
  installed: boolean
  hostname: string | null
  source: NetworkSource
  suggested: string | null
  dns: NameCheck
  ptr: PtrCheck
  certificate_covers: boolean
  /** SPF and DKIM of the mail name, looked up now. */
  records: HostRecord[]
}

/** A record the mail name needs (`purpose` spf or dkim) with its live verdict. */
export type HostRecord = {
  name: string
  type: string
  value: string
  purpose: string
  status: "ok" | "mismatch" | "missing" | "error" | "pending"
  detail?: string
}

export type AcmeStep = {
  email: string | null
  /** A settings source: `db` (saved in the panel), `env`, `default`, `unset`. */
  source: "db" | "env" | "default" | "unset"
}

export type PlanDefaults = {
  name: string
  disk_mb: number
  traffic_mb: number
  max_domains: number
  max_databases: number
  max_mailboxes: number
  /** Empty: the newest PHP installed on the server. */
  php_version: string
  cpu_percent: number
  memory_mb: number
  tasks_max: number
  shell_access: "none" | "sftp" | "ssh"
  backup_max_count: number
  backup_max_mb: number
}

export type SetupStatus = {
  show: boolean
  dismissed: boolean
  completed_at: string | null
  /** Steps the admin skipped (a skipped step that is done anyway shows as done). */
  skipped: string[]
  steps: SetupStep[]
  public_address: PublicStep
  panel: PanelStep
  mail: MailStep
  acme: AcmeStep
  defaults: { plans: number; defaults: PlanDefaults }
  customer: { customers: number; subscriptions: number }
}

/** `POST /api/setup/public-ip`: absent keeps a value, "" clears it. */
export type PublicIpChange = { ipv4?: string; ipv6?: string }

export type EchoResult = {
  endpoint: string
  ipv4: string | null
  ipv6: string | null
  errors: string[]
}

export type PanelHostResult = {
  host: string
  https: boolean
  /** Where the panel answers now. */
  url: string
}

export type DbUiHostResult = {
  host: string | null
  https: boolean
  /** Where the sign-in links start; null on the panel's origin. */
  url: string | null
}

export type SmtpProbe = {
  reachable: boolean
  target: string
  banner: string | null
  error: string | null
  /** Stable code of `error`; absent when reachable. */
  error_code?: "blocked" | "no_greeting" | "bad_greeting" | "connect_failed"
}
