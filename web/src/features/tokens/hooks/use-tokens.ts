import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"
import { toast } from "sonner"

import { actionsQueryKey } from "@/features/activity"
import { useMessages } from "@/i18n"
import { useCreateMutation } from "@/lib/use-create-mutation"
import { useErrorMessage } from "@/lib/use-error-message"
import { useRecordMutation } from "@/lib/use-record-mutation"

import {
  accountTokensQueryKey,
  createAccountToken,
  createToken,
  fetchAccountTokens,
  fetchTokens,
  revokeAccountToken,
  revokeToken,
  setAccountTokenEnabled,
  setTokenEnabled,
  tokensQueryKey,
} from "../api"
import { tokensMessages } from "../messages"
import type { ApiToken } from "../types"

/**
 * Which list a hook works on: every token of the panel (admin, Tools & Settings) or the
 * signed-in user's own tokens (admin and staff, account menu).
 */
export type TokenScope = "all" | "own"

const scopeKey = (scope: TokenScope) =>
  scope === "own" ? accountTokensQueryKey : tokensQueryKey

export function useTokens() {
  return useQuery({ queryKey: tokensQueryKey, queryFn: fetchTokens })
}

/** The signed-in user's own tokens; fetched only while `enabled`. */
export function useAccountTokens(enabled = true) {
  return useQuery({
    queryKey: accountTokensQueryKey,
    queryFn: fetchAccountTokens,
    enabled,
  })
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

export function useCreateAccountToken() {
  const t = useMessages(tokensMessages)

  return useCreateMutation({
    mutationFn: createAccountToken,
    queryKey: accountTokensQueryKey,
    alsoInvalidate: [actionsQueryKey],
    successMessage: (token) => t.created(token.name),
  })
}

export function useRevokeToken(scope: TokenScope = "all") {
  const t = useMessages(tokensMessages)

  return useRecordMutation({
    mutationFn: scope === "own" ? revokeAccountToken : revokeToken,
    invalidate: [scopeKey(scope), actionsQueryKey],
    successMessage: (token) => t.revoked(token.name),
  })
}

/** Enables or disables a token at once: the switch flips optimistically and rolls back on error. */
export function useSetTokenEnabled(scope: TokenScope = "all") {
  const queryClient = useQueryClient()
  const errorMessage = useErrorMessage()
  const queryKey = scopeKey(scope)
  const mutationFn = scope === "own" ? setAccountTokenEnabled : setTokenEnabled

  return useMutation({
    mutationFn: ({ name, enabled }: { name: string; enabled: boolean }) =>
      mutationFn(name, enabled),
    onMutate: async ({ name, enabled }) => {
      await queryClient.cancelQueries({ queryKey })
      const previous = queryClient.getQueryData<ApiToken[]>(queryKey)
      queryClient.setQueryData<ApiToken[]>(queryKey, (tokens) =>
        tokens?.map((token) =>
          token.name === name ? { ...token, enabled } : token
        )
      )
      return { previous }
    },
    onError: (error, _variables, context) => {
      queryClient.setQueryData(queryKey, context?.previous)
      toast.error(errorMessage(error))
    },
    onSettled: () => {
      void queryClient.invalidateQueries({ queryKey })
      void queryClient.invalidateQueries({ queryKey: actionsQueryKey })
    },
  })
}
