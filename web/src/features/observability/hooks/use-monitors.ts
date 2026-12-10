import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"
import { toast } from "sonner"

import { actionsQueryKey } from "@/features/activity"
import { useMessages } from "@/i18n"

import {
  createMonitor,
  fetchMonitors,
  monitorsQueryKey,
  removeMonitor,
  updateMonitor,
} from "../api"
import { alertsMessages } from "../alerts-messages"
import type { MonitorChanges, NewMonitor } from "../types"

/** Alerts of a subscription. Only for admins and staff: customers get a 403. */
export function useMonitors(subscriptionId: number, enabled: boolean) {
  return useQuery({
    queryKey: monitorsQueryKey(subscriptionId),
    queryFn: () => fetchMonitors(subscriptionId),
    enabled,
    // The evaluator runs every minute.
    refetchInterval: 60_000,
  })
}

export function useMonitorMutations(subscriptionId: number) {
  const queryClient = useQueryClient()
  const t = useMessages(alertsMessages)
  const done = (message: string) => () => {
    for (const queryKey of [
      monitorsQueryKey(subscriptionId),
      actionsQueryKey,
    ]) {
      void queryClient.invalidateQueries({ queryKey })
    }
    toast.success(message)
  }

  return {
    create: useMutation({
      mutationFn: (input: NewMonitor) => createMonitor(subscriptionId, input),
      onSuccess: done(t.created),
    }),
    update: useMutation({
      mutationFn: ({ id, changes }: { id: number; changes: MonitorChanges }) =>
        updateMonitor(id, changes),
      onSuccess: done(t.saved),
    }),
    toggle: useMutation({
      mutationFn: ({ id, enabled }: { id: number; enabled: boolean }) =>
        updateMonitor(id, { enabled }),
      onSuccess: done(t.saved),
    }),
    remove: useMutation({
      mutationFn: (id: number) => removeMonitor(id),
      onSuccess: done(t.removed),
    }),
  }
}
