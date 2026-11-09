import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"
import { toast } from "sonner"

import { actionsQueryKey } from "@/features/activity"
import { useMessages } from "@/i18n"

import {
  databaseExtensionsQueryKey,
  disableDatabaseExtension,
  enableDatabaseExtension,
  fetchDatabaseExtensions,
} from "../api"
import { databasesMessages } from "../messages"
import type { ExtensionName } from "../types"

export function useDatabaseExtensions(id: number, enabled = true) {
  return useQuery({
    queryKey: databaseExtensionsQueryKey(id),
    queryFn: () => fetchDatabaseExtensions(id),
    enabled,
  })
}

/** Enables or disables one extension; refreshes the list and the action log either way. */
export function useToggleDatabaseExtension(id: number) {
  const queryClient = useQueryClient()
  const t = useMessages(databasesMessages).extensions
  const refresh = () => {
    void queryClient.invalidateQueries({
      queryKey: databaseExtensionsQueryKey(id),
    })
    void queryClient.invalidateQueries({ queryKey: actionsQueryKey })
  }
  return useMutation({
    mutationFn: ({ name, enable }: { name: ExtensionName; enable: boolean }) =>
      enable
        ? enableDatabaseExtension(id, name)
        : disableDatabaseExtension(id, name),
    onSuccess: (ext, { enable }) => {
      refresh()
      toast.success(enable ? t.enabled(ext.name) : t.disabled(ext.name))
    },
    // Failures are logged too.
    onError: refresh,
  })
}
