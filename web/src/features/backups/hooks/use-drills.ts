import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"
import { useEffect, useRef } from "react"

import { actionsQueryKey } from "@/features/activity"
import { attentionQueryKey } from "@/features/attention"

import { listDrillOverview, listDrills, startDrill } from "../api"

const drillsKey = (subscriptionId?: number) => ["drills", subscriptionId]

/** The restore tests of every subscription with a backup (admin and staff). */
export const drillOverviewKey = ["drills", "overview"] as const

/** When a running test ends, the activity log and the attention list (a failure shows up there) refresh. */
function useRefreshWhenDone(running: boolean) {
  const client = useQueryClient()
  const wasRunning = useRef(false)
  useEffect(() => {
    if (wasRunning.current && !running) {
      void client.invalidateQueries({ queryKey: actionsQueryKey })
      void client.invalidateQueries({ queryKey: attentionQueryKey })
    }
    wasRunning.current = running
  }, [running, client])
}

/**
 * The restore tests of a subscription, newest first. Polls quickly while one runs; when it
 * ends, the activity log and the attention list (a failed test shows up there) refresh.
 */
export function useDrills(subscriptionId?: number) {
  const query = useQuery({
    queryKey: drillsKey(subscriptionId),
    queryFn: () => listDrills(subscriptionId as number),
    enabled: !!subscriptionId,
    refetchInterval: (q) =>
      q.state.data?.some((d) => d.status === "running") ? 3000 : 30_000,
  })
  useRefreshWhenDone(!!query.data?.some((d) => d.status === "running"))
  return query
}

/**
 * Where every subscription's restore tests stand, worst first. Polls quickly while any test
 * runs and refreshes the activity log and attention list when the last one ends.
 */
export function useDrillOverview() {
  const query = useQuery({
    queryKey: drillOverviewKey,
    queryFn: listDrillOverview,
    refetchInterval: (q) =>
      q.state.data?.some((r) => r.running) ? 3000 : 30_000,
  })
  useRefreshWhenDone(!!query.data?.some((r) => r.running))
  return query
}

/** Starts a restore test (admin and staff); it runs in the background. */
export function useStartDrill(subscriptionId: number) {
  const client = useQueryClient()
  return useMutation({
    mutationFn: () => startDrill(subscriptionId),
    onSuccess: async () => {
      await client.invalidateQueries({ queryKey: drillsKey(subscriptionId) })
      await client.invalidateQueries({ queryKey: drillOverviewKey })
      await client.invalidateQueries({ queryKey: actionsQueryKey })
    },
  })
}

/** Starts a restore test of the subscription given to `mutate` (the overview's rows). */
export function useStartDrillOf() {
  const client = useQueryClient()
  return useMutation({
    mutationFn: startDrill,
    onSuccess: async (_drill, subscriptionId) => {
      await client.invalidateQueries({ queryKey: drillsKey(subscriptionId) })
      await client.invalidateQueries({ queryKey: drillOverviewKey })
      await client.invalidateQueries({ queryKey: actionsQueryKey })
    },
  })
}
