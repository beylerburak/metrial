import {
  useMutation,
  useQuery,
  useQueryClient,
  type QueryClient,
} from "@tanstack/react-query"

import { actionsQueryKey } from "@/features/activity"

import {
  completeSetup,
  createDefaultPlan,
  detectIp,
  dismissSetup,
  fetchSetup,
  reopenSetup,
  setAcmeEmail,
  setDbUiHost,
  setMailHost,
  setPanelHost,
  setPublicIp,
  setupQueryKey,
  skipStep,
  smtpCheck,
} from "../api"
import type { SetupStatus } from "../types"

export function useSetup({ enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({ queryKey: setupQueryKey, queryFn: fetchSetup, enabled })
}

function refreshLog(client: QueryClient) {
  void client.invalidateQueries({ queryKey: actionsQueryKey })
}

/** A setup action whose answer is the new status: the cache is set directly. */
function useStatusMutation<TVariables>(
  mutationFn: (variables: TVariables) => Promise<SetupStatus>
) {
  const client = useQueryClient()
  return useMutation({
    mutationFn,
    onSuccess: (status) => client.setQueryData(setupQueryKey, status),
    onSettled: () => refreshLog(client),
  })
}

export const useSetPublicIp = () => useStatusMutation(setPublicIp)
export const useSetMailHost = () => useStatusMutation(setMailHost)
export const useSetAcmeEmail = () => useStatusMutation(setAcmeEmail)
export const useSkipStep = () => useStatusMutation(skipStep)
export const useDismissSetup = () => useStatusMutation(dismissSetup)
export const useCompleteSetup = () => useStatusMutation(completeSetup)
export const useReopenSetup = () => useStatusMutation(reopenSetup)

/** A setup action with its own answer; the status is read again afterwards. */
function useProbeMutation<TData, TVariables>(
  mutationFn: (variables: TVariables) => Promise<TData>,
  { refetch = true, also = [] as (readonly string[])[] } = {}
) {
  const client = useQueryClient()
  return useMutation({
    mutationFn,
    onSettled: () => {
      refreshLog(client)
      if (refetch) void client.invalidateQueries({ queryKey: setupQueryKey })
      for (const key of also) void client.invalidateQueries({ queryKey: key })
    },
  })
}

/** Asks the external IP echo service; nothing is saved. */
export const useDetectIp = () => useProbeMutation(detectIp, { refetch: false })
export const useSmtpCheck = () =>
  useProbeMutation(smtpCheck, { refetch: false })
/**
 * The panel answers on the new host after a success (the browser moves there); a failure was
 * rolled back, so the status is read again.
 */
export function useSetPanelHost() {
  const client = useQueryClient()
  return useMutation({
    mutationFn: setPanelHost,
    onError: () => void client.invalidateQueries({ queryKey: setupQueryKey }),
    onSettled: () => refreshLog(client),
  })
}
/** The status is read again on success and on failure (the vhost is rolled back then). */
export function useSetDbUiHost() {
  const client = useQueryClient()
  return useMutation({
    mutationFn: setDbUiHost,
    onSettled: () => {
      void client.invalidateQueries({ queryKey: setupQueryKey })
      refreshLog(client)
    },
  })
}
export const useCreateDefaultPlan = () =>
  useProbeMutation(createDefaultPlan, { also: [["plans"]] })
