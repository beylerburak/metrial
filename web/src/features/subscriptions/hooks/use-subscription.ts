import { useQuery } from "@tanstack/react-query"

import { fetchSubscription, subscriptionQueryKey } from "../api"

export function useSubscription(id: number) {
  return useQuery({
    queryKey: subscriptionQueryKey(id),
    queryFn: () => fetchSubscription(id),
  })
}
