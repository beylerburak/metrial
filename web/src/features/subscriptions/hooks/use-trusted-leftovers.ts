import { useQuery } from "@tanstack/react-query"

import { fetchTrustedLeftovers, subscriptionQueryKey } from "../api"

/** Loaded only while an admin is about to make the subscription trusted. */
export function useTrustedLeftovers(id: number, enabled: boolean) {
  return useQuery({
    queryKey: [...subscriptionQueryKey(id), "trusted-leftovers"],
    queryFn: () => fetchTrustedLeftovers(id),
    enabled,
  })
}
