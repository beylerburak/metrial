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
  appLogsQueryKey,
  appsQueryKey,
  controlApp,
  controlProcess,
  fetchAppLogs,
  fetchApps,
  fetchProcessLogs,
  processLogsQueryKey,
  removeProcess,
  setProcess,
  setRuntime,
  type AppVerb,
} from "../api"
import { appsMessages } from "../messages"
import type { ProcessChange, RuntimeChange } from "../types"

export const appsQuery = (subscriptionId: number) =>
  queryOptions({
    queryKey: appsQueryKey(subscriptionId),
    queryFn: () => fetchApps(subscriptionId),
  })

export function useApps(subscriptionId: number) {
  return useQuery(appsQuery(subscriptionId))
}

/** Journal tail of the site's app, or of one of its processes when `process` is set. */
export function useAppLogs(
  domainId: number,
  enabled: boolean,
  process?: string
) {
  return useQuery({
    queryKey: process
      ? processLogsQueryKey(domainId, process)
      : appLogsQueryKey(domainId),
    queryFn: () =>
      process ? fetchProcessLogs(domainId, process) : fetchAppLogs(domainId),
    enabled,
  })
}

function useRefreshApps(subscriptionId: number) {
  const queryClient = useQueryClient()
  return () => {
    for (const queryKey of [appsQueryKey(subscriptionId), actionsQueryKey]) {
      void queryClient.invalidateQueries({ queryKey })
    }
  }
}

export function useAppMutations(subscriptionId: number) {
  const t = useMessages(appsMessages)
  const refresh = useRefreshApps(subscriptionId)

  return {
    set: useMutation({
      mutationFn: ({
        domainId,
        change,
      }: {
        domainId: number
        change: RuntimeChange
      }) => setRuntime(domainId, change),
      onSuccess: () => {
        refresh()
        toast.success(t.saved)
      },
    }),
    control: useMutation({
      mutationFn: ({ domainId, verb }: { domainId: number; verb: AppVerb }) =>
        controlApp(domainId, verb),
      onSuccess: (_, { verb }) => {
        refresh()
        toast.success(t.controlled[verb])
      },
    }),
  }
}

type ProcessTarget = { domainId: number; name: string }

/** Add/edit, remove and start/stop/restart of a site's extra processes. */
export function useProcessMutations(subscriptionId: number) {
  const t = useMessages(appsMessages).processes
  const refresh = useRefreshApps(subscriptionId)

  return {
    set: useMutation({
      mutationFn: ({
        domainId,
        name,
        change,
      }: ProcessTarget & { change: ProcessChange }) =>
        setProcess(domainId, name, change),
      onSuccess: (_, { name }) => {
        refresh()
        toast.success(t.saved(name))
      },
    }),
    remove: useMutation({
      mutationFn: ({ domainId, name }: ProcessTarget) =>
        removeProcess(domainId, name),
      onSuccess: (_, { name }) => {
        refresh()
        toast.success(t.removed(name))
      },
    }),
    control: useMutation({
      mutationFn: ({
        domainId,
        name,
        verb,
      }: ProcessTarget & { verb: AppVerb }) =>
        controlProcess(domainId, name, verb),
      onSuccess: (_, { name, verb }) => {
        refresh()
        toast.success(t.controlled[verb](name))
      },
    }),
  }
}
