import { apiRequest } from "@/lib/api-client"

import type { ApiToken, CreatedToken, NewToken } from "./types"

export const tokensQueryKey = ["tokens"] as const

export function fetchTokens(): Promise<ApiToken[]> {
  return apiRequest<ApiToken[]>("/tokens")
}

export function createToken(token: NewToken): Promise<CreatedToken> {
  return apiRequest<CreatedToken>("/tokens", { method: "POST", body: token })
}

export function setTokenEnabled(
  name: string,
  enabled: boolean
): Promise<ApiToken> {
  return apiRequest<ApiToken>(`/tokens/${encodeURIComponent(name)}`, {
    method: "PUT",
    body: { enabled },
  })
}

export function revokeToken(name: string): Promise<ApiToken> {
  return apiRequest<ApiToken>(`/tokens/${encodeURIComponent(name)}`, {
    method: "DELETE",
  })
}
