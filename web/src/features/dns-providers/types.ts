export type DnsProviderKind = "cloudflare" | "manual"

export type DnsProvider = {
  id: number
  name: string
  kind: DnsProviderKind | "challtestsrv"
  /** Credentials are stored (never returned). */
  has_credentials: boolean
  /** Domains that use this provider for wildcard certificates. */
  domains: number
  created_at: string
  updated_at: string
}

export type NewDnsProvider = {
  name: string
  kind: DnsProviderKind
  token?: string
}

/** Only the fields that change; a token replaces the stored one. */
export type DnsProviderChanges = {
  name?: string
  token?: string
}

export type DnsProviderTest = { ok: boolean; message: string }
