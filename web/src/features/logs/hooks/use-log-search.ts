import { keepPreviousData, useQuery } from "@tanstack/react-query"
import { useRef } from "react"

import { searchLogs } from "../api"
import type { LogSearchParams } from "../types"

export const logSearchQueryKey = ["logs", "search"] as const

const LIVE_MS = 3000

/**
 * The first page of a search; with `live` it polls (not in a hidden tab) every 3 seconds, or
 * at twice the time a search took when the server is slower than that, so a big server is
 * never asked for the next scan while the last one is still fresh.
 */
export function useLogSearch(params: LogSearchParams, live: boolean) {
  const took = useRef(0)
  return useQuery({
    queryKey: [...logSearchQueryKey, params],
    queryFn: async () => {
      const started = performance.now()
      try {
        return await searchLogs(params)
      } finally {
        took.current = performance.now() - started
      }
    },
    // The previous answer stays on screen while a changed search loads.
    placeholderData: keepPreviousData,
    refetchInterval: live ? () => Math.max(LIVE_MS, 2 * took.current) : false,
    retry: false,
  })
}
