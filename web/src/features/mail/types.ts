import type { DomainMigration } from "./migration-types"

export type ClientSetup = {
  /** `null` while the server has no fully qualified mail host name. */
  host: string | null
  imap_port: number
  pop3_port: number
  smtps_port: number
  submission_port: number
}

/** Roundcube address of a mail domain. */
export type WebmailAddress = {
  host: string
  url: string
  /** `false`: no certificate covers the host yet, so `url` is plain http. */
  https: boolean
}

export type MailSettings = {
  enabled: boolean
  catch_all: string[]
  dkim_selector: string | null
  mailboxes: number
  aliases: number
  client: ClientSetup
  /** `null`: the server has no Roundcube or mail is off for this domain. */
  webmail: WebmailAddress | null
  created_at: string
}

/** `POST /mailboxes/:id/webmail`: opens Roundcube logged in as the mailbox, once. */
export type WebmailLink = {
  address: string
  url: string
  expires_at: string
}

export type MailDomain = {
  domain_id: number
  subscription_id: number
  name: string
  kind: string
  /** Main domains, additional domains and subdomains can have mail. */
  supported: boolean
  /** `null`: mail was never switched on. */
  mail: MailSettings | null
  /** `null`: the domain's mail was never on an old server. */
  migration: DomainMigration | null
}

export type AutoReply = {
  enabled: boolean
  subject: string
  body: string
  until: string | null
}

export type MailboxForward = {
  /** Local or external addresses that get a copy of every incoming message; empty = off. */
  to: string[]
  /** Also keep a copy in the mailbox (always true without addresses). */
  keep_copy: boolean
}

export type Mailbox = {
  id: number
  domain_id: number
  subscription_id: number
  domain: string
  local_part: string
  address: string
  /** 0 = unlimited. */
  quota_mb: number
  /** `null` before the first message arrived. */
  used_bytes: number | null
  autoreply: AutoReply
  forward: MailboxForward
  /** Folder names and POP3 ids mail clients see (admins choose; Plesk for moved mailboxes). */
  client_layout: ClientLayout
  /** Has CRAM-MD5/DIGEST-MD5 hashes (password set since they are kept). */
  legacy_auth_ready: boolean
  created_at: string
  updated_at: string
}

/** `metrial`: folders at the top, Junk; `plesk`: folders under `INBOX.`, Spam, Plesk POP3 ids. */
export type ClientLayout = "metrial" | "plesk"

export type MailboxCredentials = Mailbox & {
  /** Only when the panel generated it; shown once. */
  password: string | null
}

export type MailAlias = {
  id: number
  domain_id: number
  subscription_id: number
  domain: string
  local_part: string
  address: string
  targets: string[]
  created_at: string
  updated_at: string
}

export type MailOverview = {
  subscription_id: number
  suspended: boolean
  /** The server runs the mail stack; off in dev mode. */
  server_enabled: boolean
  max_mailboxes: number
  /** 0 = unlimited. */
  disk_mb: number
  /** Bytes the subscription's mailboxes use. */
  mail_used_bytes: number
  domains: MailDomain[]
  mailboxes: Mailbox[]
  aliases: MailAlias[]
}

export type MailRecordPurpose =
  "mx" | "host" | "spf" | "dkim" | "dmarc" | "client" | "webmail"

export type MailRecordStatus =
  "ok" | "mismatch" | "missing" | "error" | "pending"

export type MailRecordCheck = {
  name: string
  type: "MX" | "TXT" | "A" | "AAAA" | "SRV"
  value: string
  purpose: MailRecordPurpose
  optional: boolean
  /** Set: the value is unknown until this is configured (`value` is empty). */
  missing?: "mail_hostname"
  found: string[]
  status: MailRecordStatus
  /** Short reason in English: expected vs found; for `ok` how it was accepted. */
  detail?: string
}

export type MailDnsStatus = "ok" | "partial" | "mismatch" | "missing"

/** `GET /api/mail/server` (admin). */
export type ServerMail = {
  /** The mail host name; `null` while it is not set. */
  hostname: string | null
  /** Where root, postmaster, abuse, ... of the host name go. */
  admin_email: string | null
  admin_email_source: "setting" | "first_admin"
  aliases: string[]
  /** SPF and DKIM of the host name, looked up now. */
  records: MailRecordCheck[]
}

export type MailDnsCheck = {
  domain: string
  status: MailDnsStatus
  records: MailRecordCheck[]
}

export type NewMailbox = {
  local_part: string
  password?: string
  quota_mb?: number
  /** Admins only. */
  client_layout?: ClientLayout
}

export type AutoReplyInput = {
  enabled?: boolean
  subject?: string
  body?: string
  until?: string | null
}

export type MailboxChanges = {
  quota_mb?: number
  autoreply?: AutoReplyInput
  forward?: { to?: string[]; keep_copy?: boolean }
  /** Admins only. */
  client_layout?: ClientLayout
}

/** Server-level Roundcube status (admin only). */
export type WebmailStatus = {
  enabled: boolean
  installed: boolean
  running: boolean
  /** e.g. "1.6.5". */
  version: string | null
  /** Distribution package version, e.g. "1.6.5+dfsg-1+deb12u12". */
  package: string | null
  /** Mail domains that have a webmail address. */
  domains: number
}
