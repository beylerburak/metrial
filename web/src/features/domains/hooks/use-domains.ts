import { queryOptions, useQuery } from "@tanstack/react-query"

import { domainsQueryKey, fetchDomains } from "../api"

export const domainsQuery = (subscriptionId: number) =>
  queryOptions({
    queryKey: domainsQueryKey(subscriptionId),
    queryFn: () => fetchDomains(subscriptionId),
  })

export function useDomains(subscriptionId: number) {
  return useQuery(domainsQuery(subscriptionId))
}
