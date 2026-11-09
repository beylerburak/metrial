import { useQuery } from "@tanstack/react-query"

import { domainsQueryKey, fetchDomains } from "../api"

export function useDomains(subscriptionId: number) {
  return useQuery({
    queryKey: domainsQueryKey(subscriptionId),
    queryFn: () => fetchDomains(subscriptionId),
  })
}
