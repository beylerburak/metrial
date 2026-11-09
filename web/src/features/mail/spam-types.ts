/** Spam filtering (rspamd): server defaults, per domain / mailbox overrides, counters. */

export type SpamAction = "junk" | "header"

export type SpamCounts = { scanned: number; junk: number; reject: number }

export type SpamWindow = {
  inbound: SpamCounts
  outbound: SpamCounts
  domains: Record<string, SpamCounts>
}

export type SpamServerSettings = {
  enabled: boolean
  action: SpamAction
  junk_score: number
  reject: boolean
  reject_score: number
  /** Needs Redis (`status.redis`). */
  greylist: boolean
}

export type SpamServerStatus = {
  installed: boolean
  running: boolean
  version: string | null
  scanned: number | null
  learned_spam: number | null
  learned_ham: number | null
  redis: boolean
  day: SpamWindow
  week: SpamWindow
  /** Why rspamd could not be asked, when it couldn't. */
  error: string | null
}

export type SpamServer = {
  settings: SpamServerSettings
  updated_at: string
  status: SpamServerStatus
}

/** A domain's or mailbox's own settings; `null` inherits. Allow/deny lists add up. */
export type SpamOverride = {
  enabled: boolean | null
  action: SpamAction | null
  junk_score: number | null
  reject: boolean | null
  reject_score: number | null
  allow: string[]
  deny: string[]
}

/** What applies after server, domain and mailbox settings are combined. */
export type SpamEffective = {
  enabled: boolean
  action: SpamAction
  junk_score: number
  /** `null`: never rejected. */
  reject_score: number | null
  allow: string[]
  deny: string[]
}

export type DomainSpam = {
  domain_id: number
  subscription_id: number
  domain: string
  override: SpamOverride
  effective: SpamEffective
  /** `null` when rspamd is not installed. */
  day: SpamCounts | null
  week: SpamCounts | null
}

export type MailboxSpam = {
  mailbox_id: number
  domain_id: number
  address: string
  override: SpamOverride
  effective: SpamEffective
}

export type SubscriptionSpam = {
  subscription_id: number
  installed: boolean
  server: SpamServerSettings
  domains: DomainSpam[]
  mailboxes: MailboxSpam[]
}

/** PATCH body for a domain or mailbox: a field set to `null` inherits again. */
export type SpamOverrideChanges = Partial<SpamOverride>
