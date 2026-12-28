import { useQuery } from "@tanstack/react-query"

import { fetchSubscriptions, subscriptionsQueryKey } from "../api"

const ACTIVE_POLL_MS = 3000
const IDLE_POLL_MS = 60_000

/**
 * Every project the user may see. The sidebar shows their state live, so this refreshes often
 * while something deploys and now and then otherwise (never in a background tab).
 */
export function useSubscriptions() {
  return useQuery({
    queryKey: subscriptionsQueryKey,
    queryFn: fetchSubscriptions,
    refetchInterval: (query) =>
      query.state.data?.some(
        (p) =>
          p.deployment_status === "queued" || p.deployment_status === "running"
      )
        ? ACTIVE_POLL_MS
        : IDLE_POLL_MS,
  })
}
