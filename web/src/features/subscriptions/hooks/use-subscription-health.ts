import { useQuery } from "@tanstack/react-query"

import { fetchSubscriptionHealth, subscriptionHealthQueryKey } from "../api"

/** Status, certificate, backup, uptime, disk, PHP and attention; refreshed every minute. */
export function useSubscriptionHealth(id: number) {
  return useQuery({
    queryKey: subscriptionHealthQueryKey(id),
    queryFn: () => fetchSubscriptionHealth(id),
    refetchInterval: 60_000,
  })
}
