export type RedirectCode = 301 | 302 | 307 | 308

export type DomainKind = "main" | "domain" | "subdomain" | "alias" | "redirect"

/** `selfsigned`: temporary, made by the panel; Let's Encrypt replaces it once DNS points here. */
export type CertificateSource = "letsencrypt" | "custom" | "selfsigned"

export type Certificate = {
  domain_id: number
  source: CertificateSource
  issuer: string
  names: string[]
  expires_at: string
  auto_renew: boolean
  issued_at: string
  last_renewal_at: string | null
  last_renewal_error: string | null
  /** Covers `*.<domain>` (DNS-01). */
  wildcard: boolean
}

/** A TXT record to publish for a wildcard order. */
export type TxtRecord = { name: string; value: string }

export type WildcardResult = {
  status: "issued" | "pending"
  domain: Domain
  records: TxtRecord[]
}

export type DnsRecord = {
  name: string
  type: "A" | "AAAA"
  value: string
}

/** `full`: query strings included; `strip`: path only; `off`: no access log and no traffic statistics. */
export type AccessLogQuery = "full" | "strip" | "off"

export type Domain = {
  id: number
  subscription_id: number
  name: string
  /** The placeholder name of a project without a domain: no address, DNS or certificate. */
  private: boolean
  /** "Private" in the UI: served only over the server's Tailscale network. */
  tailnet_only: boolean
  kind: DomainKind
  /** Relative to the subscription home; `null` for redirects. */
  docroot: string | null
  www: boolean
  /** Extra host names the site also answers on (never for a redirect). */
  hosts: string[]
  redirect_url: string | null
  redirect_code: RedirectCode | null
  /** Redirects append the request path and query to `redirect_url`. */
  redirect_keep_path: boolean
  force_https: boolean
  hsts: boolean
  http3: boolean
  /** What the access log keeps of the request URI. */
  access_log_query: AccessLogQuery
  created_at: string
  certificate: Certificate | null
  docroot_path: string | null
  /** Records the customer must set at their DNS provider. */
  dns_records: DnsRecord[]
  /** DNS provider used for wildcard certificates; `null` = manual. */
  dns_provider: string | null
  /** TXT records of a started manual wildcard order. */
  dns_challenge: TxtRecord[]
  /** How the Let's Encrypt certificate proves control; renewals follow it. */
  acme_challenge: AcmeChallenge
  /** Public DNS resolves only to Cloudflare addresses (proxied, orange cloud). */
  behind_cloudflare: boolean
}

export type AcmeChallenge = "http-01" | "dns-01"

/** Optional explicit challenge for a certificate order; `dns-01` is admin/staff only. */
export type IssueOptions = {
  challenge?: AcmeChallenge
  /** DNS provider id (with `dns-01`). */
  provider?: number
}

export type NewDomain = {
  name: string
  kind: Exclude<DomainKind, "main">
  docroot?: string
  www?: boolean
  redirect_url?: string
  redirect_code?: RedirectCode
  redirect_keep_path?: boolean
  tailnet_only?: boolean
}

/** `PATCH /domains/{id}`: changes to an existing domain. */
export type DomainUpdate = {
  /** Also serve `www.<name>` (vhost and the next certificate order). */
  www?: boolean
  /** Replaces the extra host names; `[]` clears. */
  hosts?: string[]
  /** `strip` logs the path without the query string; `off` disables the access log. */
  access_log_query?: AccessLogQuery
}

export type DnsStatus =
  "ok" | "partial" | "mismatch" | "missing" | "unconfigured" | "cloudflare"

export type DnsCheck = {
  domain: string
  status: DnsStatus
  /** Resolves only to Cloudflare addresses. */
  behind_cloudflare: boolean
  records: (DnsRecord & {
    found: string[]
    status: "ok" | "mismatch" | "missing" | "cloudflare"
  })[]
  lookups: { name: string; addresses: string[] }[]
}

export type SslOptions = {
  force_https?: boolean
  hsts?: boolean
  http3?: boolean
  auto_renew?: boolean
}

export type CertificateOverview = Omit<Certificate, "domain_id"> & {
  domain_id: number
  domain: string
  kind: DomainKind
  subscription_id: number
  subscription_domain: string
}

export type ProbeHint =
  | "unreachable"
  | "cloudflare_challenge"
  | "cloudflare_origin_tls"
  | "cloudflare_origin_down"
  | "redirect_rule"
  | "always_https"
  | "other_origin"
  | "other_server"

/** Let's Encrypt HTTP-01 reachability check of one domain (`POST /domains/{id}/ssl/probe`). */
export type ProbeResult = {
  domain: string
  reachable: boolean
  behind_cloudflare: boolean
  checks: {
    name: string
    url: string
    ok: boolean
    status: number | null
    redirects: string[]
    via_cloudflare: boolean
    error: string | null
    /** After a failure: this server serves the file when asked directly. */
    served_here?: boolean
    hint: ProbeHint | null
  }[]
  hint: ProbeHint | null
  message: string | null
}

export type ExistingAddressRecord = {
  name: string
  type: "A" | "AAAA" | "CNAME"
  content: string
  proxied: boolean
}

export type PrivateDnsResult =
  | {
      status: "conflict"
      existing: ExistingAddressRecord[]
      desired: DnsRecord[]
      confirmation: string
    }
  | ({
      created: DnsRecord[]
      unchanged: DnsRecord[]
      removed: ExistingAddressRecord[]
    } & (
      | { status: "applied" }
      | {
          status: "incomplete"
          failed: {
            operation: "create" | "remove"
            name: string
            type: string
            value: string
          }
        }
    ))
