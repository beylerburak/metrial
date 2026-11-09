import { useQuery } from "@tanstack/react-query"

import { deploymentQueryKey, fetchDeployment } from "../api"
import { isActive } from "../lib/deployment"

const POLL_MS = 2000

/** One deployment with its log; `id` is `null` while no log view is open. */
export function useDeployment(id: number | null) {
  return useQuery({
    queryKey: deploymentQueryKey(id ?? 0),
    queryFn: () => fetchDeployment(id ?? 0),
    enabled: id !== null,
    refetchInterval: (query) =>
      query.state.data && isActive(query.state.data.status) ? POLL_MS : false,
  })
}
