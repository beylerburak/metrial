import { useMutation, useQueryClient } from "@tanstack/react-query"
import { toast } from "sonner"

import { actionsQueryKey } from "@/features/activity"
import { useMessages } from "@/i18n"

import {
  changeDatabasePassword,
  createDatabase,
  databasesQueryKey,
  deleteDatabase,
  importDatabase,
} from "../api"
import { databasesMessages } from "../messages"
import type { NewDatabase } from "../types"

/** Refreshes every database list (subscription + admin page) and the action log. */
function useRefresh() {
  const queryClient = useQueryClient()
  return () => {
    void queryClient.invalidateQueries({ queryKey: databasesQueryKey })
    void queryClient.invalidateQueries({ queryKey: actionsQueryKey })
  }
}

export function useCreateDatabase(subscriptionId: number) {
  const refresh = useRefresh()
  const t = useMessages(databasesMessages)
  return useMutation({
    mutationFn: (database: NewDatabase) =>
      createDatabase(subscriptionId, database),
    onSuccess: (created) => {
      refresh()
      toast.success(t.created(created.name))
    },
    // Failures are logged too.
    onError: refresh,
  })
}

export function useChangeDatabasePassword(id: number) {
  const refresh = useRefresh()
  const t = useMessages(databasesMessages)
  return useMutation({
    mutationFn: () => changeDatabasePassword(id),
    onSuccess: () => {
      refresh()
      toast.success(t.passwordChanged)
    },
    onError: refresh,
  })
}

export function useDeleteDatabase(id: number, name: string) {
  const refresh = useRefresh()
  const t = useMessages(databasesMessages)
  return useMutation({
    mutationFn: (confirm: string) => deleteDatabase(id, confirm),
    onSuccess: () => {
      refresh()
      toast.success(t.deleted(name))
    },
    onError: refresh,
  })
}

export function useImportDatabase(id: number) {
  const refresh = useRefresh()
  const t = useMessages(databasesMessages)
  return useMutation({
    mutationFn: ({ file, password }: { file: File; password: string }) =>
      importDatabase(id, file, password),
    onSuccess: (database) => {
      refresh()
      toast.success(t.imported(database.name))
    },
    onError: refresh,
  })
}
