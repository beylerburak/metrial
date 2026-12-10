import { apiRequest } from "@/lib/api-client"

import type { AttentionResponse } from "./types"

export const attentionQueryKey = ["attention"] as const

export function fetchAttention(): Promise<AttentionResponse> {
  return apiRequest<AttentionResponse>("/attention")
}
