import { keepPreviousData, useQuery } from "@tanstack/react-query"

import { searchLogs } from "../api"
import type { LogSearchParams } from "../types"

export const logSearchQueryKey = ["logs", "search"] as const

/** The first page of a search; with `live` it polls every 3 seconds (not in a hidden tab). */
export function useLogSearch(params: LogSearchParams, live: boolean) {
  return useQuery({
    queryKey: [...logSearchQueryKey, params],
    queryFn: () => searchLogs(params),
    // The previous answer stays on screen while a changed search loads.
    placeholderData: keepPreviousData,
    refetchInterval: live ? 3000 : false,
    retry: false,
  })
}
