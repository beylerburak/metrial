import { apiRequest } from "@/lib/api-client"

import type { ApiToken, CreatedToken, NewAccountToken, NewToken } from "./types"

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

/** Own tokens of the signed-in admin or staff user (the account page). */
export const accountTokensQueryKey = ["account", "tokens"] as const

export function fetchAccountTokens(): Promise<ApiToken[]> {
  return apiRequest<ApiToken[]>("/account/tokens")
}

export function createAccountToken(
  token: NewAccountToken
): Promise<CreatedToken> {
  return apiRequest<CreatedToken>("/account/tokens", {
    method: "POST",
    body: token,
  })
}

export function setAccountTokenEnabled(
  name: string,
  enabled: boolean
): Promise<ApiToken> {
  return apiRequest<ApiToken>(`/account/tokens/${encodeURIComponent(name)}`, {
    method: "PUT",
    body: { enabled },
  })
}

export function revokeAccountToken(name: string): Promise<ApiToken> {
  return apiRequest<ApiToken>(`/account/tokens/${encodeURIComponent(name)}`, {
    method: "DELETE",
  })
}
