import { apiRequest } from "@/lib/api-client"

import type { Overview, ServerStatus } from "./types"

export const overviewQueryKey = ["server", "overview"] as const
export const serverStatusQueryKey = ["server", "status"] as const

export function fetchOverview(): Promise<Overview> {
  return apiRequest<Overview>("/server/overview")
}

export function fetchServerStatus(): Promise<ServerStatus> {
  return apiRequest<ServerStatus>("/server/status")
}
