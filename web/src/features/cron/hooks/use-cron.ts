import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"
import { toast } from "sonner"

import { actionsQueryKey } from "@/features/activity"
import { useMessages } from "@/i18n"

import {
  createCronJob,
  cronQueryKey,
  cronRunsQueryKey,
  fetchCronJobs,
  fetchCronRuns,
  removeCronJob,
  runCronJob,
  setCronJobEnabled,
  updateCronJob,
} from "../api"
import { cronMessages } from "../messages"
import type { CronChanges, NewCronJob } from "../types"

export function useCronJobs(subscriptionId: number) {
  return useQuery({
    queryKey: cronQueryKey(subscriptionId),
    queryFn: () => fetchCronJobs(subscriptionId),
  })
}

export function useCronRuns(jobId: number, enabled: boolean) {
  return useQuery({
    queryKey: cronRunsQueryKey(jobId),
    queryFn: () => fetchCronRuns(jobId),
    enabled,
  })
}

/** Refreshes the job list, run history and the activity log. */
function useRefresh(subscriptionId: number) {
  const queryClient = useQueryClient()
  return () => {
    for (const queryKey of [
      cronQueryKey(subscriptionId),
      ["cron-runs"],
      actionsQueryKey,
    ]) {
      void queryClient.invalidateQueries({ queryKey })
    }
  }
}

export function useCronMutations(subscriptionId: number) {
  const refresh = useRefresh(subscriptionId)
  const t = useMessages(cronMessages)
  const done = (message: string) => () => {
    refresh()
    toast.success(message)
  }

  return {
    create: useMutation({
      mutationFn: (job: NewCronJob) => createCronJob(subscriptionId, job),
      onSuccess: done(t.created),
    }),
    update: useMutation({
      mutationFn: ({ id, changes }: { id: number; changes: CronChanges }) =>
        updateCronJob(id, changes),
      onSuccess: done(t.saved),
    }),
    toggle: useMutation({
      mutationFn: ({ id, enabled }: { id: number; enabled: boolean }) =>
        setCronJobEnabled(id, enabled),
      onSuccess: (job) => {
        refresh()
        toast.success(job.enabled ? t.enabledToast : t.disabledToast)
      },
    }),
    run: useMutation({
      mutationFn: (id: number) => runCronJob(id),
      onSuccess: done(t.started),
    }),
    remove: useMutation({
      mutationFn: (id: number) => removeCronJob(id),
      onSuccess: done(t.removeDialog.removed),
    }),
  }
}
