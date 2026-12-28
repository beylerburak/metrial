import { apiRequest } from "@/lib/api-client"

import type {
  CertificateOverview,
  DnsCheck,
  Domain,
  DomainUpdate,
  NewDomain,
  ProbeResult,
  PrivateDnsResult,
  SslOptions,
  IssueOptions,
  WildcardResult,
} from "./types"

export const domainsQueryKey = (subscriptionId: number) =>
  ["domains", subscriptionId] as const

export const dnsQueryKey = (domainId: number) =>
  ["domain-dns", domainId] as const

export const certificatesQueryKey = ["certificates"] as const

export function fetchDomains(subscriptionId: number): Promise<Domain[]> {
  return apiRequest<Domain[]>(`/projects/${subscriptionId}/domains`)
}

export function addDomain(
  subscriptionId: number,
  domain: NewDomain
): Promise<Domain> {
  return apiRequest<Domain>(`/projects/${subscriptionId}/domains`, {
    method: "POST",
    body: domain,
  })
}

/** Changes an existing domain (e.g. `www`); answers the updated domain. */
export function updateDomain(
  domainId: number,
  update: DomainUpdate
): Promise<Domain> {
  return apiRequest<Domain>(`/domains/${domainId}`, {
    method: "PATCH",
    body: update,
  })
}

/** Making a private domain public needs `confirm`: its name. */
export function setDomainPrivate(
  domain: Domain,
  tailnetOnly: boolean
): Promise<Domain> {
  return apiRequest<Domain>(`/domains/${domain.id}/private`, {
    method: "PUT",
    body: {
      tailnet_only: tailnetOnly,
      confirm: tailnetOnly ? undefined : domain.name,
    },
  })
}

export function removeDomain(domain: Domain): Promise<void> {
  return apiRequest<void>(`/domains/${domain.id}`, {
    method: "DELETE",
    body: { confirm: domain.name },
  })
}

export function fetchDns(domainId: number): Promise<DnsCheck> {
  return apiRequest<DnsCheck>(`/domains/${domainId}/dns`)
}

/** Without options the domain's stored challenge is used (HTTP-01 by default). */
export function issueCertificate(
  domainId: number,
  options?: IssueOptions
): Promise<Domain> {
  return apiRequest<Domain>(`/domains/${domainId}/ssl/letsencrypt`, {
    method: "POST",
    body: options ?? {},
  })
}

/** Fetches a random file through the domain's public names, like Let's Encrypt's HTTP-01. */
export function probeCertificate(domainId: number): Promise<ProbeResult> {
  return apiRequest<ProbeResult>(`/domains/${domainId}/ssl/probe`, {
    method: "POST",
  })
}

/** Temporary self-signed certificate (HTTPS for testing before the DNS points here). */
export function selfSignedCertificate(domainId: number): Promise<Domain> {
  return apiRequest<Domain>(`/domains/${domainId}/ssl/self-signed`, {
    method: "POST",
  })
}

/** `provider`: a DNS provider id, 0 = manual; omitted = the domain's own. Admin only. */
export function issueWildcard(
  domainId: number,
  provider?: number
): Promise<WildcardResult> {
  return apiRequest<WildcardResult>(`/domains/${domainId}/ssl/wildcard`, {
    method: "POST",
    body: provider === undefined ? {} : { provider },
  })
}

export function verifyWildcard(domainId: number): Promise<WildcardResult> {
  return apiRequest<WildcardResult>(
    `/domains/${domainId}/ssl/wildcard/verify`,
    { method: "POST" }
  )
}

export function uploadCertificate(
  domainId: number,
  body: { private_key: string; certificate: string }
): Promise<Domain> {
  return apiRequest<Domain>(`/domains/${domainId}/ssl`, {
    method: "PUT",
    body,
  })
}

export function configureSsl(
  domainId: number,
  options: SslOptions
): Promise<Domain> {
  return apiRequest<Domain>(`/domains/${domainId}/ssl`, {
    method: "PATCH",
    body: options,
  })
}

export function removeCertificate(domain: Domain): Promise<Domain> {
  return apiRequest<Domain>(`/domains/${domain.id}/ssl`, {
    method: "DELETE",
    body: { confirm: domain.name },
  })
}

export function fetchCertificates(): Promise<CertificateOverview[]> {
  return apiRequest<CertificateOverview[]>("/certificates")
}

export function publishPrivateDns(
  id: number,
  providerId: number,
  confirm?: string
) {
  return apiRequest<PrivateDnsResult>(`/domains/${id}/private-dns`, {
    method: "POST",
    body: { provider_id: providerId, confirm },
  })
}
