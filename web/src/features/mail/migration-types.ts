export type MailCertSource = "dns01" | "upload" | "import"

export type MailHostAlias = {
  id: number
  name: string
  cert_source: MailCertSource | null
  dns_provider_id: number | null
  dns_provider: string | null
  issuer: string | null
  expires_at: string | null
  has_certificate: boolean
  last_error: string | null
  created_at: string
  updated_at: string
}

export type MailTls = "tls" | "starttls" | "none"
export type MailRelayTls = "encrypt" | "may" | "none"
export type MailSyncMethod = "imap" | "import" | "staged"

export type MailSource = {
  id: number
  name: string
  host: string
  imap_port: number
  imap_tls: MailTls
  pop3_port: number
  pop3_tls: MailTls
  smtp_port: number
  relay_port: number
  relay_tls: MailRelayTls
  relay_user: string | null
  has_relay_password: boolean
  verify_cert: boolean
  sync_method: MailSyncMethod
  master_user: string | null
  has_master_password: boolean
  import_source_id: number | null
  import_source: string | null
  /** `staged`: the pre-copied tree below /var/lib/metrial/mail-staging. */
  staging_dir: string
  domains: number
  created_at: string
  updated_at: string
}

export type NewMailSource = {
  name: string
  host: string
  imap_port?: number
  imap_tls?: MailTls
  pop3_port?: number
  pop3_tls?: MailTls
  smtp_port?: number
  relay_port?: number
  relay_tls?: MailRelayTls
  relay_user?: string
  relay_password?: string
  verify_cert?: boolean
  sync_method?: MailSyncMethod
  master_user?: string
  master_password?: string
  import_source?: number
  /** Empty clears it. */
  staging_dir?: string
}

/** All optional; an empty password keeps the stored one, `import_source: 0` detaches. */
export type MailSourceChanges = Partial<NewMailSource>

export type MailSourceCheck = {
  service: "imap" | "pop3" | "smtp" | "relay"
  port: number
  ok: boolean
  detail: string
}

export type MailSourceTest = { ok: boolean; checks: MailSourceCheck[] }

export type RemoteState = "remote" | "syncing" | "final" | "local"

export type RemoteSyncEntry = {
  address: string
  ok: boolean
  error?: string
}

/** A DNS record to change after the cutover (same shape the DNS peek lists). */
export type MailRecord = {
  name: string
  type: "MX" | "TXT" | "A" | "AAAA" | "SRV"
  value: string
  purpose: string
  optional: boolean
  missing?: string
}

export type RemoteDomain = {
  id: number
  name: string
  source_id: number
  source: string
  state: RemoteState
  progress: string | null
  last_sync_at: string | null
  last_sync_error: string | null
  last_sync_report: RemoteSyncEntry[]
  cutover_at: string | null
  domain_id: number | null
  subscription_id: number | null
  mail_enabled: boolean
  mailboxes: number
  created_at: string
  updated_at: string
  dns: MailRecord[] | null
}

export type CutoverResult = { domain: RemoteDomain; steps: string[] }

/** The migration summary on a subscription's mail domain. */
export type DomainMigration = {
  id: number
  state: RemoteState
  source: string
  progress: string | null
  last_sync_error: string | null
}

/** `encrypt` = STARTTLS required, `tls` = TLS from the first byte (465), `may`, `none`. */
export type OutboundRelayTls = "encrypt" | "tls" | "may" | "none"

/** An outbound relay (smarthost); the password is write-only. */
export type MailRelay = {
  id: number
  name: string
  host: string
  port: number
  tls: OutboundRelayTls
  username: string
  has_password: boolean
  recipient_domains: string[]
  sender_domains: string[]
  is_default: boolean
  created_at: string
  updated_at: string
}

export type NewMailRelay = {
  name: string
  host: string
  port?: number
  tls?: OutboundRelayTls
  username?: string
  password?: string
  recipient_domains?: string[]
  sender_domains?: string[]
  is_default?: boolean
}

/** All optional; an empty password keeps the stored one, an empty username removes the login. */
export type MailRelayChanges = Partial<NewMailRelay>

export type RelayImport = {
  created: MailRelay[]
  updated: MailRelay[]
  /** Rules on the source that were left out, and why. */
  skipped: string[]
}

export type ProtocolCount = {
  protocol: string
  method: string
  transport: string
  origin: string
  logins: number
  users: number
}

export type FolderNumbers = {
  messages: number
  uidvalidity: number
  uidnext: number
}

export type FolderStatus = {
  name: string
  source: FolderNumbers | null
  here: FolderNumbers | null
}

export type MailboxDiff = {
  address: string
  layout: string
  ok: boolean
  error: string | null
  folders: FolderStatus[]
  to_copy: number
  uidvalidity_changes: number
}

export type SourceRelayRule = {
  kind: "recipient" | "default"
  domain: string
  relay: string
  has_login: boolean
  covered: boolean
}

export type DnsChange = {
  type: string
  name: string
  current: string[]
  wanted: string
  action: "ok" | "change" | "add" | "keep"
  note: string | null
}

export type Preflight = {
  domain: string
  source: string
  state: string
  sync_method: string
  mailboxes: {
    here: number
    plesk_layout: number
    legacy_ready: number
    source: number | null
    source_bytes: number | null
  }
  protocols: ProtocolCount[] | null
  legacy_auth_offered: boolean
  relays_here: MailRelay[]
  source_relays: SourceRelayRule[]
  dns: DnsChange[]
  sync: MailboxDiff[]
  warnings: string[]
}
