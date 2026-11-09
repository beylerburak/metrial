import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"

import { actionsQueryKey } from "@/features/activity"
import { useMessages } from "@/i18n"
import { useCreateMutation } from "@/lib/use-create-mutation"
import { useRecordMutation } from "@/lib/use-record-mutation"

import {
  createMailRelay,
  fetchMailRelays,
  fetchPreflight,
  importMailRelays,
  mailRelaysQueryKey,
  preflightQueryKey,
  removeMailRelay,
  updateMailRelay,
} from "../migration-api"
import type { MailRelayChanges } from "../migration-types"
import { relayMessages } from "../relay-messages"

export function useMailRelays() {
  return useQuery({ queryKey: mailRelaysQueryKey, queryFn: fetchMailRelays })
}

export function useMailRelayMutations() {
  const t = useMessages(relayMessages).relays.toasts
  const refresh = [mailRelaysQueryKey, actionsQueryKey]
  const queryClient = useQueryClient()
  return {
    create: useCreateMutation({
      mutationFn: createMailRelay,
      queryKey: mailRelaysQueryKey,
      alsoInvalidate: [actionsQueryKey],
      successMessage: (r) => t.created(r.name),
    }),
    update: useRecordMutation({
      mutationFn: ({
        id,
        changes,
      }: {
        id: number
        changes: MailRelayChanges
      }) => updateMailRelay(id, changes),
      invalidate: refresh,
      successMessage: (r) => t.saved(r.name),
    }),
    remove: useRecordMutation({
      mutationFn: removeMailRelay,
      invalidate: refresh,
      successMessage: (r) => t.removed(r.name),
    }),
    /** The caller shows the result (created / updated / skipped). */
    importRelays: useMutation({
      mutationFn: importMailRelays,
      onSettled: () => {
        for (const queryKey of refresh)
          void queryClient.invalidateQueries({ queryKey })
      },
    }),
  }
}

/** The pre-flight report (SSH + IMAP on the old server: slow, so fetched on demand only). */
export function usePreflight(id: number | null) {
  return useQuery({
    queryKey: preflightQueryKey(id ?? 0),
    queryFn: () => fetchPreflight(id as number),
    enabled: id !== null,
    retry: false,
    staleTime: 60_000,
    refetchOnWindowFocus: false,
  })
}
