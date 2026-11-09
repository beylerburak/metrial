import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"

import {
  acceptInvite,
  changePassword,
  confirmTotp,
  disableTotp,
  enrollTotp,
  fetchAccountSessions,
  fetchInvite,
  revokeAccountSession,
  revokeOtherSessions,
  sessionsQueryKey,
} from "../api"
import { sessionQueryKey } from "../query-keys"

export function useInvite(token: string) {
  return useQuery({
    queryKey: ["auth", "invite", token],
    queryFn: () => fetchInvite(token),
    retry: false,
    staleTime: Infinity,
  })
}

export function useAcceptInvite() {
  return useMutation({ mutationFn: acceptInvite })
}

export function useAccountSessions(enabled: boolean) {
  return useQuery({
    queryKey: sessionsQueryKey,
    queryFn: fetchAccountSessions,
    enabled,
  })
}

export function useRevokeSession() {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: revokeAccountSession,
    onSuccess: () =>
      queryClient.invalidateQueries({ queryKey: sessionsQueryKey }),
  })
}

export function useRevokeOtherSessions() {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: revokeOtherSessions,
    onSuccess: () =>
      queryClient.invalidateQueries({ queryKey: sessionsQueryKey }),
  })
}

export function useEnrollTotp() {
  return useMutation({ mutationFn: enrollTotp })
}

export function useConfirmTotp() {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: confirmTotp,
    // The session query tells the UI whether 2FA is on; refetch it after the recovery codes
    // were shown (the dialog keeps its own state until closed).
    onSuccess: () =>
      queryClient.invalidateQueries({ queryKey: sessionQueryKey }),
  })
}

export function useDisableTotp() {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: disableTotp,
    onSuccess: () =>
      queryClient.invalidateQueries({ queryKey: sessionQueryKey }),
  })
}

export function useChangePassword() {
  return useMutation({ mutationFn: changePassword })
}
