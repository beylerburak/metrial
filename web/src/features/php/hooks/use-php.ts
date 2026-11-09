import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"

import { actionsQueryKey } from "@/features/activity"

import { fetchPhp, phpQueryKey, updatePhp } from "../api"
import type { PhpUpdate } from "../types"

export function usePhp(subscriptionId: number) {
  return useQuery({
    queryKey: phpQueryKey(subscriptionId),
    queryFn: () => fetchPhp(subscriptionId),
  })
}

/** Saves a PHP change; refreshes the subscription (PHP on/off) and the action log. */
export function useUpdatePhp(subscriptionId: number) {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: (update: PhpUpdate) => updatePhp(subscriptionId, update),
    onSuccess: (view) => {
      queryClient.setQueryData(phpQueryKey(subscriptionId), view)
      void queryClient.invalidateQueries({ queryKey: ["subscriptions"] })
    },
    onSettled: () => {
      void queryClient.invalidateQueries({ queryKey: actionsQueryKey })
    },
  })
}
