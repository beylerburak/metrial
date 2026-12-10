import { useQuery } from "@tanstack/react-query"

import { fetchSiteMap, siteMapQueryKey } from "../api"

export function useSiteMap(subscriptionId: number) {
  return useQuery({
    queryKey: siteMapQueryKey(subscriptionId),
    queryFn: () => fetchSiteMap(subscriptionId),
    refetchInterval: 30_000,
    staleTime: 10_000,
  })
}
