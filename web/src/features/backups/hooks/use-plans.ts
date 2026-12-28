import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"

import { actionsQueryKey } from "@/features/activity"

import {
  createPlan,
  getPlanRun,
  listPlanRuns,
  listPlans,
  listProjectPlans,
  setProjectPlan,
  removePlan,
  runPlan,
  setPlanEnabled,
  updatePlan,
} from "../api"
import type { PlanInput, Run } from "../plan-types"

export const plansQueryKey = ["backup-plans"] as const

const POLL_MS = 3000
const running = (runs: Pick<Run, "status">[] | undefined) =>
  !!runs?.some((r) => r.status === "running")

export function usePlans() {
  return useQuery({
    queryKey: plansQueryKey,
    queryFn: listPlans,
    // Poll while a run is in progress so its status and the next run update.
    refetchInterval: (query) =>
      running(
        query.state.data?.flatMap((p) => (p.last_run ? [p.last_run] : []))
      )
        ? POLL_MS
        : false,
  })
}

export function usePlanRuns(planId: number | null) {
  return useQuery({
    queryKey: [...plansQueryKey, planId, "runs"],
    queryFn: () => listPlanRuns(planId as number),
    enabled: planId !== null,
    refetchInterval: (query) => (running(query.state.data) ? POLL_MS : false),
  })
}

export function usePlanRun(runId: number | null) {
  return useQuery({
    queryKey: [...plansQueryKey, "run", runId],
    queryFn: () => getPlanRun(runId as number),
    enabled: runId !== null,
    refetchInterval: (query) =>
      query.state.data?.status === "running" ? POLL_MS : false,
  })
}

function useRefreshPlans() {
  const client = useQueryClient()
  return async () => {
    await client.invalidateQueries({ queryKey: plansQueryKey })
    await client.invalidateQueries({ queryKey: actionsQueryKey })
  }
}

export function useSavePlan() {
  const refresh = useRefreshPlans()
  return useMutation({
    mutationFn: (v: { id?: number; body: PlanInput }) =>
      v.id === undefined ? createPlan(v.body) : updatePlan(v.id, v.body),
    onSuccess: refresh,
  })
}

export function useSetPlanEnabled() {
  const refresh = useRefreshPlans()
  return useMutation({
    mutationFn: (v: { id: number; enabled: boolean }) =>
      setPlanEnabled(v.id, v.enabled),
    onSettled: refresh,
  })
}

export function useRemovePlan() {
  const refresh = useRefreshPlans()
  return useMutation({ mutationFn: removePlan, onSuccess: refresh })
}

/** The run shows up in the list and the history; backups appear in the subscriptions' lists. */
export function useRunPlan() {
  const client = useQueryClient()
  const refresh = useRefreshPlans()
  return useMutation({
    mutationFn: runPlan,
    onSettled: async () => {
      await refresh()
      await client.invalidateQueries({ queryKey: ["backups"] })
    },
  })
}

export function useProjectPlans(project: number) {
  return useQuery({
    queryKey: [...plansQueryKey, "project", project],
    queryFn: () => listProjectPlans(project),
  })
}

export function useSetProjectPlan(project: number) {
  const refresh = useRefreshPlans()
  return useMutation({
    mutationFn: ({ plan, included }: { plan: number; included: boolean }) =>
      setProjectPlan(project, plan, included),
    onSettled: refresh,
  })
}
