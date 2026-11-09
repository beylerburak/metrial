import { apiRequest } from "@/lib/api-client"

import type {
  CutoverResult,
  MailHostAlias,
  MailRelay,
  MailRelayChanges,
  MailSource,
  MailSourceChanges,
  MailSourceTest,
  NewMailRelay,
  NewMailSource,
  Preflight,
  RelayImport,
  RemoteDomain,
} from "./migration-types"

export const mailHostsQueryKey = ["mail", "hosts"] as const
export const mailSourcesQueryKey = ["mail", "sources"] as const
export const remoteDomainsQueryKey = ["mail", "remote-domains"] as const

export function fetchMailHosts() {
  return apiRequest<MailHostAlias[]>("/mail/hosts")
}

export function createMailHost(name: string) {
  return apiRequest<MailHostAlias>("/mail/hosts", {
    method: "POST",
    body: { name },
  })
}

export function removeMailHost(id: number) {
  return apiRequest<MailHostAlias>(`/mail/hosts/${id}`, { method: "DELETE" })
}

export function issueMailHost(id: number, provider?: number) {
  return apiRequest<MailHostAlias>(`/mail/hosts/${id}/issue`, {
    method: "POST",
    body: provider ? { provider } : {},
  })
}

export function uploadMailHost(
  id: number,
  input: { key_pem: string; chain_pem: string }
) {
  return apiRequest<MailHostAlias>(`/mail/hosts/${id}/upload`, {
    method: "POST",
    body: input,
  })
}

export function importMailHost(id: number, source: number) {
  return apiRequest<MailHostAlias>(`/mail/hosts/${id}/import`, {
    method: "POST",
    body: { source },
  })
}

export function fetchMailSources() {
  return apiRequest<MailSource[]>("/mail/sources")
}

export function createMailSource(input: NewMailSource) {
  return apiRequest<MailSource>("/mail/sources", {
    method: "POST",
    body: input,
  })
}

export function updateMailSource(id: number, changes: MailSourceChanges) {
  return apiRequest<MailSource>(`/mail/sources/${id}`, {
    method: "PUT",
    body: changes,
  })
}

export function removeMailSource(id: number) {
  return apiRequest<MailSource>(`/mail/sources/${id}`, { method: "DELETE" })
}

export function testMailSource(id: number) {
  return apiRequest<MailSourceTest>(`/mail/sources/${id}/test`, {
    method: "POST",
  })
}

export function fetchRemoteDomains() {
  return apiRequest<RemoteDomain[]>("/mail/remote-domains")
}

export function fetchRemoteDomain(id: number) {
  return apiRequest<RemoteDomain>(`/mail/remote-domains/${id}`)
}

export function createRemoteDomain(input: { name: string; source: number }) {
  return apiRequest<RemoteDomain>("/mail/remote-domains", {
    method: "POST",
    body: input,
  })
}

export function updateRemoteDomain(id: number, source: number) {
  return apiRequest<RemoteDomain>(`/mail/remote-domains/${id}`, {
    method: "PUT",
    body: { source },
  })
}

export function removeRemoteDomain(id: number, confirm: string) {
  return apiRequest<RemoteDomain>(`/mail/remote-domains/${id}`, {
    method: "DELETE",
    body: { confirm },
  })
}

export function cutoverRemoteDomain(id: number) {
  return apiRequest<CutoverResult>(`/mail/remote-domains/${id}/cutover`, {
    method: "POST",
  })
}

export function rollbackRemoteDomain(id: number, confirm: string) {
  return apiRequest<RemoteDomain>(`/mail/remote-domains/${id}/rollback`, {
    method: "POST",
    body: { confirm },
  })
}

export const mailRelaysQueryKey = ["mail", "relays"] as const
export const preflightQueryKey = (id: number) =>
  ["mail", "preflight", id] as const

export function fetchMailRelays() {
  return apiRequest<MailRelay[]>("/mail/relays")
}

export function createMailRelay(input: NewMailRelay) {
  return apiRequest<MailRelay>("/mail/relays", { method: "POST", body: input })
}

export function updateMailRelay(id: number, changes: MailRelayChanges) {
  return apiRequest<MailRelay>(`/mail/relays/${id}`, {
    method: "PUT",
    body: changes,
  })
}

export function removeMailRelay(id: number) {
  return apiRequest<MailRelay>(`/mail/relays/${id}`, { method: "DELETE" })
}

export function importMailRelays(source: number) {
  return apiRequest<RelayImport>("/mail/relays/import", {
    method: "POST",
    body: { source },
  })
}

export function fetchPreflight(id: number) {
  return apiRequest<Preflight>(`/mail/remote-domains/${id}/preflight`)
}
