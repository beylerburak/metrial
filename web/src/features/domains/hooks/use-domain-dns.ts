import { useQuery } from "@tanstack/react-query"

import { dnsQueryKey, fetchDns } from "../api"

/** Live DNS check; cached for a minute so the list does not re-resolve on every render. */
export function useDomainDns(domainId: number) {
  return useQuery({
    queryKey: dnsQueryKey(domainId),
    queryFn: () => fetchDns(domainId),
    staleTime: 60_000,
  })
}
