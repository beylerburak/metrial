import { apiRequest } from "@/lib/api-client"

import type {
  DnsProvider,
  DnsProviderChanges,
  DnsProviderTest,
  NewDnsProvider,
} from "./types"

export const dnsProvidersQueryKey = ["dns-providers"] as const

export function fetchDnsProviders(): Promise<DnsProvider[]> {
  return apiRequest<DnsProvider[]>("/dns-providers")
}

export function createDnsProvider(input: NewDnsProvider): Promise<DnsProvider> {
  return apiRequest<DnsProvider>("/dns-providers", {
    method: "POST",
    body: input,
  })
}

export function updateDnsProvider({
  id,
  changes,
}: {
  id: number
  changes: DnsProviderChanges
}): Promise<DnsProvider> {
  return apiRequest<DnsProvider>(`/dns-providers/${id}`, {
    method: "PUT",
    body: changes,
  })
}

export function removeDnsProvider(id: number): Promise<DnsProvider> {
  return apiRequest<DnsProvider>(`/dns-providers/${id}`, { method: "DELETE" })
}

export function testDnsProvider(id: number): Promise<DnsProviderTest> {
  return apiRequest<DnsProviderTest>(`/dns-providers/${id}/test`, {
    method: "POST",
  })
}
