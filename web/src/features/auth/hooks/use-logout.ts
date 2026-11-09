import { useMutation, useQueryClient } from "@tanstack/react-query"

import { logout } from "../api"
import { sessionQueryKey } from "../query-keys"

export function useLogout() {
  const queryClient = useQueryClient()

  return useMutation({
    mutationFn: logout,
    onSettled: () => {
      queryClient.setQueryData(sessionQueryKey, null)
      queryClient.removeQueries({
        predicate: (query) => query.queryKey[0] !== sessionQueryKey[0],
      })
    },
  })
}
