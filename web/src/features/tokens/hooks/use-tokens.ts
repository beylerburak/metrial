import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"
import { toast } from "sonner"

import { actionsQueryKey } from "@/features/activity"
import { useMessages } from "@/i18n"
import { useCreateMutation } from "@/lib/use-create-mutation"
import { useErrorMessage } from "@/lib/use-error-message"
import { useRecordMutation } from "@/lib/use-record-mutation"

import {
  createToken,
  fetchTokens,
  revokeToken,
  setTokenEnabled,
  tokensQueryKey,
} from "../api"
import { tokensMessages } from "../messages"
import type { ApiToken } from "../types"

export function useTokens() {
  return useQuery({ queryKey: tokensQueryKey, queryFn: fetchTokens })
}

export function useCreateToken() {
  const t = useMessages(tokensMessages)

  return useCreateMutation({
    mutationFn: createToken,
    queryKey: tokensQueryKey,
    alsoInvalidate: [actionsQueryKey],
    successMessage: (token) => t.created(token.name),
  })
}

export function useRevokeToken() {
  const t = useMessages(tokensMessages)

  return useRecordMutation({
    mutationFn: revokeToken,
    invalidate: [tokensQueryKey, actionsQueryKey],
    successMessage: (token) => t.revoked(token.name),
  })
}

/** Enables or disables a token at once: the switch flips optimistically and rolls back on error. */
export function useSetTokenEnabled() {
  const queryClient = useQueryClient()
  const errorMessage = useErrorMessage()

  return useMutation({
    mutationFn: ({ name, enabled }: { name: string; enabled: boolean }) =>
      setTokenEnabled(name, enabled),
    onMutate: async ({ name, enabled }) => {
      await queryClient.cancelQueries({ queryKey: tokensQueryKey })
      const previous = queryClient.getQueryData<ApiToken[]>(tokensQueryKey)
      queryClient.setQueryData<ApiToken[]>(tokensQueryKey, (tokens) =>
        tokens?.map((token) =>
          token.name === name ? { ...token, enabled } : token
        )
      )
      return { previous }
    },
    onError: (error, _variables, context) => {
      queryClient.setQueryData(tokensQueryKey, context?.previous)
      toast.error(errorMessage(error))
    },
    onSettled: () => {
      void queryClient.invalidateQueries({ queryKey: tokensQueryKey })
      void queryClient.invalidateQueries({ queryKey: actionsQueryKey })
    },
  })
}
