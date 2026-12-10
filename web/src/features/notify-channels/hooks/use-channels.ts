import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"

import { actionsQueryKey } from "@/features/activity"
import { useMessages } from "@/i18n"
import { useCreateMutation } from "@/lib/use-create-mutation"
import { useRecordMutation } from "@/lib/use-record-mutation"

import {
  channelsQueryKey,
  createChannel,
  fetchChannels,
  removeChannel,
  testChannel,
  updateChannel,
} from "../api"
import { channelsMessages } from "../messages"

/** `enabled: false` for logins that may not read the channels (they are admin-only). */
export function useChannels(enabled = true) {
  return useQuery({
    queryKey: channelsQueryKey,
    queryFn: fetchChannels,
    enabled,
  })
}

export function useCreateChannel() {
  const t = useMessages(channelsMessages)

  return useCreateMutation({
    mutationFn: createChannel,
    queryKey: channelsQueryKey,
    alsoInvalidate: [actionsQueryKey],
    successMessage: (channel) => t.created(channel.name),
  })
}

export function useUpdateChannel() {
  const t = useMessages(channelsMessages)

  return useRecordMutation({
    mutationFn: updateChannel,
    invalidate: [channelsQueryKey, actionsQueryKey],
    successMessage: (channel) => t.saved(channel.name),
  })
}

export function useRemoveChannel() {
  const t = useMessages(channelsMessages)

  return useRecordMutation({
    mutationFn: removeChannel,
    invalidate: [channelsQueryKey, actionsQueryKey],
    successMessage: (channel) => t.removed(channel.name),
  })
}

/** The caller shows the toast: a failed test is the interesting outcome. */
export function useTestChannel() {
  const queryClient = useQueryClient()

  return useMutation({
    mutationFn: testChannel,
    onSettled: () => {
      void queryClient.invalidateQueries({ queryKey: channelsQueryKey })
      void queryClient.invalidateQueries({ queryKey: actionsQueryKey })
    },
  })
}
