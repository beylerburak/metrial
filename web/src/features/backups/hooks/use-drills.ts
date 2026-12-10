import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"
import { useEffect, useRef } from "react"

import { actionsQueryKey } from "@/features/activity"
import { attentionQueryKey } from "@/features/attention"

import { listDrills, startDrill } from "../api"

const drillsKey = (subscriptionId?: number) => ["drills", subscriptionId]

/**
 * The restore tests of a subscription, newest first. Polls quickly while one runs; when it
 * ends, the activity log and the attention list (a failed test shows up there) refresh.
 */
export function useDrills(subscriptionId?: number) {
  const client = useQueryClient()
  const query = useQuery({
    queryKey: drillsKey(subscriptionId),
    queryFn: () => listDrills(subscriptionId as number),
    enabled: !!subscriptionId,
    refetchInterval: (q) =>
      q.state.data?.some((d) => d.status === "running") ? 3000 : 30_000,
  })
  const running = !!query.data?.some((d) => d.status === "running")
  const wasRunning = useRef(false)
  useEffect(() => {
    if (wasRunning.current && !running) {
      void client.invalidateQueries({ queryKey: actionsQueryKey })
      void client.invalidateQueries({ queryKey: attentionQueryKey })
    }
    wasRunning.current = running
  }, [running, client])
  return query
}

/** Starts a restore test (admin and staff); it runs in the background. */
export function useStartDrill(subscriptionId: number) {
  const client = useQueryClient()
  return useMutation({
    mutationFn: () => startDrill(subscriptionId),
    onSuccess: async () => {
      await client.invalidateQueries({ queryKey: drillsKey(subscriptionId) })
      await client.invalidateQueries({ queryKey: actionsQueryKey })
    },
  })
}
