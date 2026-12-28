import { useQuery } from "@tanstack/react-query"

import { fetchAdminOnlyLeftovers, subscriptionQueryKey } from "../api"

/** Loaded only while an admin is about to hide the project from staff. */
export function useAdminOnlyLeftovers(id: number, enabled: boolean) {
  return useQuery({
    queryKey: [...subscriptionQueryKey(id), "admin-only-leftovers"],
    queryFn: () => fetchAdminOnlyLeftovers(id),
    enabled,
  })
}
