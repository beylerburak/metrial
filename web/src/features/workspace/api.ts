import { apiRequest } from "@/lib/api-client"

import type { SearchHit } from "./types"

export const searchQueryKey = ["search"] as const

/** `GET /api/search?q=` across subscriptions, customers and domains. */
export function fetchSearch(q: string, limit = 5): Promise<SearchHit[]> {
  const params = new URLSearchParams({ q, limit: String(limit) })
  return apiRequest<SearchHit[]>(`/search?${params}`)
}
