import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"

import { actionsQueryKey } from "@/features/activity"

import { mailQueryKey } from "../api"
import {
  fetchSpamServer,
  fetchSubscriptionSpam,
  spamServerQueryKey,
  subscriptionSpamQueryKey,
  updateDomainSpam,
  updateMailboxSpam,
  updateSpamServer,
} from "../spam-api"
import type { SpamOverrideChanges, SpamServerSettings } from "../spam-types"

/** Server spam filter settings and rspamd status; admin only. */
export function useSpamServer() {
  return useQuery({ queryKey: spamServerQueryKey, queryFn: fetchSpamServer })
}

export function useSubscriptionSpam(subscriptionId: number, enabled = true) {
  return useQuery({
    queryKey: subscriptionSpamQueryKey(subscriptionId),
    queryFn: () => fetchSubscriptionSpam(subscriptionId),
    enabled,
  })
}

/** Refreshes every mail query (spam included) and the activity log. */
function useRefresh() {
  const queryClient = useQueryClient()
  return () => {
    for (const queryKey of [mailQueryKey, actionsQueryKey]) {
      void queryClient.invalidateQueries({ queryKey })
    }
  }
}

export function useSpamMutations() {
  const refresh = useRefresh()
  return {
    server: useMutation({
      mutationFn: (changes: Partial<SpamServerSettings>) =>
        updateSpamServer(changes),
      onSuccess: refresh,
    }),
    domain: useMutation({
      mutationFn: ({
        id,
        changes,
      }: {
        id: number
        changes: SpamOverrideChanges
      }) => updateDomainSpam(id, changes),
      onSuccess: refresh,
    }),
    mailbox: useMutation({
      mutationFn: ({
        id,
        changes,
      }: {
        id: number
        changes: SpamOverrideChanges
      }) => updateMailboxSpam(id, changes),
      onSuccess: refresh,
    }),
  }
}
