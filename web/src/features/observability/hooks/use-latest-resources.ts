import { useQuery } from "@tanstack/react-query"

import { resources } from "../api"
import type { Resource } from "../types"

/** Samples older than this say nothing about now. */
const FRESH_MS = 30 * 60 * 1000

/** The newest CPU and memory sample; null when there is no recent one. */
export function useLatestResources(id: number): Resource | null {
  const { data, dataUpdatedAt } = useQuery({
    queryKey: ["resources", id],
    queryFn: () => resources(id),
  })
  const newest = data?.at(-1)
  return newest && dataUpdatedAt - Date.parse(newest.sampled_at) < FRESH_MS
    ? newest
    : null
}
