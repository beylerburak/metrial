import { apiRequest } from "@/lib/api-client"

import type { LogSearch, LogSearchParams } from "./types"

export function searchLogs(params: LogSearchParams) {
  const query = new URLSearchParams()
  if (params.q.trim()) query.set("q", params.q.trim())
  if (params.from && params.to) {
    query.set("from", params.from)
    query.set("to", params.to)
  } else {
    query.set("range", params.range)
  }
  if (params.before) query.set("before", params.before)
  if (params.limit) query.set("limit", String(params.limit))
  return apiRequest<LogSearch>(`/logs/search?${query}`)
}
