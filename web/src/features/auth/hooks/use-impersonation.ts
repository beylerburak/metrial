import { useMutation, useQueryClient } from "@tanstack/react-query"

import { impersonateCustomer, stopImpersonation } from "../api"
import { sessionQueryKey } from "../query-keys"
import type { User } from "../types"

/** Everything except the session itself is scoped to the previous identity. */
function useSwitchIdentity() {
  const queryClient = useQueryClient()
  return (user: User) => {
    queryClient.removeQueries({
      predicate: (query) => query.queryKey[0] !== sessionQueryKey[0],
    })
    queryClient.setQueryData(sessionQueryKey, user)
  }
}

/** Admin: act as a customer. The caller navigates afterwards. */
export function useImpersonate() {
  const switchIdentity = useSwitchIdentity()
  return useMutation({
    mutationFn: impersonateCustomer,
    onSuccess: switchIdentity,
  })
}

/** Back to the admin identity. The caller navigates afterwards. */
export function useStopImpersonation() {
  const switchIdentity = useSwitchIdentity()
  return useMutation({
    mutationFn: stopImpersonation,
    onSuccess: switchIdentity,
  })
}
