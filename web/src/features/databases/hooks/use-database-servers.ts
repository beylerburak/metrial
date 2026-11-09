import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"
import { useEffect, useState } from "react"
import { toast } from "sonner"

import { actionsQueryKey } from "@/features/activity"
import { useMessages } from "@/i18n"
import { useRecordMutation } from "@/lib/use-record-mutation"

import {
  checkDatabaseServer,
  clearDatabaseServer,
  databaseEnginesQueryKey,
  databaseServerCheckQueryKey,
  databaseServersQueryKey,
  fetchDatabaseServers,
  saveDatabaseServer,
  testDatabaseServer,
} from "../api"
import { databasesMessages } from "../messages"
import type {
  DatabaseEngine,
  DatabaseServerInput,
  LeftBehindDatabase,
} from "../types"

const REFRESH = [
  databaseServersQueryKey,
  databaseEnginesQueryKey,
  actionsQueryKey,
]

/** Admin only. */
export function useDatabaseServers(enabled = true) {
  return useQuery({
    queryKey: databaseServersQueryKey,
    queryFn: fetchDatabaseServers,
    enabled,
  })
}

/** Debounced preview of a change to `host:port`; off while `enabled` is false. */
export function useDatabaseServerCheck(
  engine: DatabaseEngine,
  host: string,
  port: number,
  enabled: boolean
) {
  const [target, setTarget] = useState({ host, port })
  useEffect(() => {
    const id = setTimeout(() => setTarget({ host, port }), 300)
    return () => clearTimeout(id)
  }, [host, port])
  const settled = target.host === host && target.port === port
  const query = useQuery({
    queryKey: databaseServerCheckQueryKey(engine, target.host, target.port),
    queryFn: () => checkDatabaseServer(engine, target.host, target.port),
    enabled: enabled && settled,
    staleTime: 10_000,
  })
  return { ...query, settled }
}

/** Warns about the databases a forced change left on the old server. */
function useLeftBehindToast() {
  const t = useMessages(databasesMessages)
  return (left: LeftBehindDatabase[]) => {
    if (left.length === 0) return
    toast.warning(t.servers.leftBehind.toast(left.length, left[0].server), {
      description: t.servers.leftBehind.names(
        left.map((d) => `${d.name} (${d.domain})`)
      ),
      duration: 15_000,
    })
  }
}

export function useSaveDatabaseServer() {
  const t = useMessages(databasesMessages)
  const leftBehind = useLeftBehindToast()

  return useRecordMutation({
    mutationFn: ({
      engine,
      input,
    }: {
      engine: DatabaseEngine
      input: DatabaseServerInput
    }) => saveDatabaseServer(engine, input),
    invalidate: REFRESH,
    successMessage: (_, { engine }) => t.servers.saved(t.engines[engine]),
    onSuccess: (result) => leftBehind(result.left_behind),
  })
}

export function useClearDatabaseServer() {
  const t = useMessages(databasesMessages)
  const leftBehind = useLeftBehindToast()

  return useRecordMutation({
    mutationFn: ({
      engine,
      force,
    }: {
      engine: DatabaseEngine
      force: boolean
    }) => clearDatabaseServer(engine, force),
    invalidate: REFRESH,
    successMessage: (_, { engine }) => t.servers.cleared(t.engines[engine]),
    onSuccess: (result) => leftBehind(result.left_behind),
  })
}

/** The caller shows the toast: a failed test is the interesting outcome. */
export function useTestDatabaseServer() {
  const queryClient = useQueryClient()

  return useMutation({
    mutationFn: testDatabaseServer,
    onSettled: () => {
      for (const queryKey of REFRESH) {
        void queryClient.invalidateQueries({ queryKey })
      }
    },
  })
}
