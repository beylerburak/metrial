import { useQuery } from "@tanstack/react-query"

import {
  fetchOverview,
  fetchServerStatus,
  fetchSetupChecklist,
  overviewQueryKey,
  serverStatusQueryKey,
  setupChecklistQueryKey,
} from "../api"

/** Counts and the needs-attention list; refreshed every minute while open. */
export function useOverview() {
  return useQuery({
    queryKey: overviewQueryKey,
    queryFn: fetchOverview,
    refetchInterval: 60_000,
  })
}

/** Host health; load and memory move, so it refreshes every 15 seconds. */
export function useServerStatus() {
  return useQuery({
    queryKey: serverStatusQueryKey,
    queryFn: fetchServerStatus,
    refetchInterval: 15_000,
  })
}

/** The "Finish setting up" checklist (admin only: pass `enabled` from `useIsAdmin`). */
export function useSetupChecklist(enabled: boolean) {
  return useQuery({
    queryKey: setupChecklistQueryKey,
    queryFn: fetchSetupChecklist,
    enabled,
    refetchInterval: 60_000,
  })
}
