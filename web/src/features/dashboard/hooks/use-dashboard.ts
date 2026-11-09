import { useQuery } from "@tanstack/react-query"

import {
  fetchOverview,
  fetchServerStatus,
  overviewQueryKey,
  serverStatusQueryKey,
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
