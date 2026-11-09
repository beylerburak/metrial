import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"

import { actionsQueryKey } from "@/features/activity"

import {
  createBackup,
  getQuota,
  getRecoveryKey,
  listBackups,
  listSubscriptionOptions,
  removeBackup,
  restoreBackup,
} from "../api"

export function useBackups(subscriptionId?: number) {
  return useQuery({
    queryKey: ["backups", subscriptionId],
    queryFn: () => listBackups(subscriptionId),
    // A running backup finishes in the background.
    refetchInterval: 5000,
  })
}

export function useBackupQuota(subscriptionId?: number) {
  return useQuery({
    queryKey: ["backup-quota", subscriptionId],
    queryFn: () => getQuota(subscriptionId as number),
    enabled: !!subscriptionId,
  })
}

export function useSubscriptionOptions() {
  return useQuery({
    queryKey: ["backup-subscription-options"],
    queryFn: listSubscriptionOptions,
  })
}

function useRefreshBackups() {
  const client = useQueryClient()
  return async () => {
    await client.invalidateQueries({ queryKey: ["backups"] })
    await client.invalidateQueries({ queryKey: ["backup-quota"] })
    await client.invalidateQueries({ queryKey: actionsQueryKey })
  }
}

export function useCreateBackup() {
  const refresh = useRefreshBackups()
  return useMutation({
    mutationFn: createBackup,
    onSuccess: refresh,
  })
}

export function useRemoveBackup() {
  const refresh = useRefreshBackups()
  return useMutation({ mutationFn: removeBackup, onSuccess: refresh })
}

export function useRestoreBackup() {
  const refresh = useRefreshBackups()
  return useMutation({
    mutationFn: (v: Parameters<typeof restoreBackup>[0]) => restoreBackup(v),
    onSuccess: refresh,
  })
}

/** Logged as `backup.recovery_key` (without the key), so the activity list refreshes. */
export function useRecoveryKey() {
  const client = useQueryClient()
  return useMutation({
    mutationFn: getRecoveryKey,
    onSettled: () => client.invalidateQueries({ queryKey: actionsQueryKey }),
  })
}
