import {
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query"
import { toast } from "sonner"

import { actionsQueryKey } from "@/features/activity"
import { useMessages } from "@/i18n"

import {
  checkStack,
  controlStack,
  createStack,
  exposeStack,
  fetchStackLogs,
  fetchStacks,
  removeStack,
  stackLogsQueryKey,
  stacksQueryKey,
  unexposeStack,
  updateStack,
} from "../api"
import { stacksMessages } from "../messages"
import type {
  NewRoute,
  NewStack,
  StackChange,
  StackCheckRequest,
  StackVerb,
} from "../types"

export const stacksQuery = (subscriptionId: number) =>
  queryOptions({
    queryKey: stacksQueryKey(subscriptionId),
    queryFn: () => fetchStacks(subscriptionId),
  })

export function useStacks(subscriptionId: number) {
  return useQuery(stacksQuery(subscriptionId))
}

export function useStackLogs(
  stackId: number,
  service: string,
  lines: number,
  enabled: boolean
) {
  return useQuery({
    queryKey: stackLogsQueryKey(stackId, service, lines),
    queryFn: () => fetchStackLogs(stackId, service, lines),
    enabled,
  })
}

export function useCheckStack(subscriptionId: number) {
  return useMutation({
    mutationFn: (request: StackCheckRequest) =>
      checkStack(subscriptionId, request),
  })
}

export function useStackMutations(subscriptionId: number) {
  const queryClient = useQueryClient()
  const t = useMessages(stacksMessages)
  const refresh = () => {
    for (const queryKey of [
      stacksQueryKey(subscriptionId),
      // Domains' runtime column shows which domains a stack serves.
      ["domains", subscriptionId, "apps"],
      actionsQueryKey,
    ]) {
      void queryClient.invalidateQueries({ queryKey })
    }
  }

  return {
    create: useMutation({
      mutationFn: (stack: NewStack) => createStack(subscriptionId, stack),
      onSuccess: () => {
        refresh()
        toast.success(t.toasts.created)
      },
    }),
    update: useMutation({
      mutationFn: ({ id, change }: { id: number; change: StackChange }) =>
        updateStack(id, change),
      onSuccess: () => {
        refresh()
        toast.success(t.toasts.updated)
      },
    }),
    control: useMutation({
      mutationFn: ({ id, verb }: { id: number; verb: StackVerb }) =>
        controlStack(id, verb),
      onSuccess: (_, { verb }) => {
        refresh()
        toast.success(t.toasts[verb])
      },
      // A failed build leaves its message on the stack (`error`): show the fresh state too.
      onError: refresh,
    }),
    expose: useMutation({
      mutationFn: ({ id, route }: { id: number; route: NewRoute }) =>
        exposeStack(id, route),
      onSuccess: () => {
        refresh()
        toast.success(t.toasts.exposed)
      },
    }),
    unexpose: useMutation({
      mutationFn: ({
        id,
        domainId,
        path,
      }: {
        id: number
        domainId: number
        path?: string
      }) => unexposeStack(id, domainId, path),
      onSuccess: () => {
        refresh()
        toast.success(t.toasts.unexposed)
      },
    }),
    remove: useMutation({
      mutationFn: ({ id, confirm }: { id: number; confirm: string }) =>
        removeStack(id, confirm),
      onSuccess: () => {
        refresh()
        toast.success(t.toasts.removed)
      },
    }),
  }
}
