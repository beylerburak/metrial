import { useQuery } from "@tanstack/react-query"

import { fetchSubscriptions, subscriptionsQueryKey } from "../api"

export function useSubscriptions() {
  return useQuery({
    queryKey: subscriptionsQueryKey,
    queryFn: fetchSubscriptions,
  })
}
