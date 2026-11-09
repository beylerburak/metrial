import { useMutation, useQueryClient } from "@tanstack/react-query"

import { login } from "../api"
import { sessionQueryKey } from "../query-keys"

export function useLogin() {
  const queryClient = useQueryClient()

  return useMutation({
    mutationFn: login,
    onSuccess: (user) => {
      queryClient.setQueryData(sessionQueryKey, user)
    },
  })
}
