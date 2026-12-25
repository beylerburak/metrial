import {
  useMutation,
  useQueries,
  useQuery,
  useQueryClient,
  type QueryKey,
} from "@tanstack/react-query"
import { toast } from "sonner"

import { actionsQueryKey } from "@/features/activity"
import { useMessages } from "@/i18n"
import { useRecordMutation } from "@/lib/use-record-mutation"

import {
  cancelRun,
  connectSource,
  discoverSource,
  discoveryQueryKey,
  fetchDiscovery,
  fetchPlan,
  fetchRun,
  fetchRuns,
  fetchSources,
  removeSource,
  resumeRun,
  runQueryKey,
  runsQueryKey,
  sourcesQueryKey,
  startRuns,
  testSource,
} from "../api"
import { isActive } from "../lib/format"
import { limiter } from "../lib/limit"
import { importMessages } from "../messages"
import type { ImportOptions, RunSummary } from "../types"

const POLL_MS = 2000

export function useSources() {
  return useQuery({ queryKey: sourcesQueryKey, queryFn: fetchSources })
}

export function useDiscovery(sourceId: number) {
  return useQuery({
    queryKey: discoveryQueryKey(sourceId),
    queryFn: () => fetchDiscovery(sourceId),
  })
}

/** Runs of one source; refetches every 2s while any is queued or running. */
export function useRuns(sourceId: number) {
  return useQuery({
    queryKey: [...runsQueryKey, sourceId],
    queryFn: () => fetchRuns(sourceId),
    refetchInterval: (query) =>
      (query.state.data as RunSummary[] | undefined)?.some((r) =>
        isActive(r.status)
      )
        ? POLL_MS
        : false,
  })
}

export function useRun(id: number) {
  return useQuery({
    queryKey: runQueryKey(id),
    queryFn: () => fetchRun(id),
    refetchInterval: (query) =>
      query.state.data && isActive(query.state.data.status) ? POLL_MS : false,
  })
}

/** A plan reads the source over SSH: a few at a time, or the server turns them away. */
const planTurn = limiter(3)

function planQuery(
  sourceId: number,
  key: string | null,
  options: ImportOptions
) {
  return {
    queryKey: ["import", "plan", sourceId, key, options],
    queryFn: ({ signal }: { signal: AbortSignal }) =>
      planTurn(() => {
        signal.throwIfAborted()
        return fetchPlan({ sourceId, key: key as string, options })
      }),
    retry: false,
    staleTime: 0,
    gcTime: 0,
  }
}

/** Only fetched while the peek is open. */
export function usePlan(
  sourceId: number,
  key: string | null,
  options: ImportOptions
) {
  return useQuery({
    ...planQuery(sourceId, key, options),
    enabled: key !== null,
  })
}

/** One plan per key, for starting several at once. */
export function usePlans(
  sourceId: number,
  keys: string[],
  options: ImportOptions
) {
  return useQueries({
    queries: keys.map((key) => planQuery(sourceId, key, options)),
  })
}

function refresh(
  queryClient: ReturnType<typeof useQueryClient>,
  keys: QueryKey[]
) {
  for (const queryKey of keys) {
    void queryClient.invalidateQueries({ queryKey })
  }
}

/** The caller shows the outcome: an unreachable server is a result, not an error. */
export function useConnectSource() {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: connectSource,
    onSettled: () =>
      refresh(queryClient, [
        sourcesQueryKey,
        ["import", "discovery"],
        actionsQueryKey,
      ]),
  })
}

export function useTestSource() {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: testSource,
    onSettled: () => refresh(queryClient, [sourcesQueryKey, actionsQueryKey]),
  })
}

export function useRemoveSource() {
  const t = useMessages(importMessages)
  return useRecordMutation({
    mutationFn: removeSource,
    invalidate: [sourcesQueryKey, runsQueryKey, actionsQueryKey],
    successMessage: (s) => t.source.removed(s.name),
  })
}

export function useDiscover() {
  const t = useMessages(importMessages)
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: discoverSource,
    onSuccess: (discovery) => {
      queryClient.setQueryData(
        discoveryQueryKey(discovery.source_id),
        discovery
      )
      toast.success(t.list.refreshed(discovery.subscriptions.length))
    },
    onSettled: () => refresh(queryClient, [sourcesQueryKey, actionsQueryKey]),
  })
}

export function useStartRuns() {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: startRuns,
    onSettled: () =>
      refresh(queryClient, [
        runsQueryKey,
        ["import", "discovery"],
        actionsQueryKey,
      ]),
  })
}

export function useCancelRun() {
  const t = useMessages(importMessages)
  return useRecordMutation({
    mutationFn: cancelRun,
    invalidate: [runsQueryKey, ["import", "run"], actionsQueryKey],
    successMessage: () => t.runs.cancelled,
  })
}

export function useResumeRun() {
  const t = useMessages(importMessages)
  return useRecordMutation({
    mutationFn: resumeRun,
    invalidate: [
      runsQueryKey,
      ["import", "run"],
      ["import", "discovery"],
      actionsQueryKey,
    ],
    successMessage: () => t.runs.resumed,
  })
}
