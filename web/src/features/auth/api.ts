import { apiRequest, isUnauthorized } from "@/lib/api-client"

import type {
  AccountSession,
  Credentials,
  InviteInfo,
  TotpEnrollment,
  User,
} from "./types"

type UserResponse = { user: User }

export const sessionsQueryKey = ["auth", "sessions"] as const

export async function fetchCurrentUser(): Promise<User | null> {
  try {
    const { user } = await apiRequest<UserResponse>("/auth/me")
    return user
  } catch (error) {
    if (isUnauthorized(error)) {
      return null
    }
    throw error
  }
}

/** 401 `totp_required` / `invalid_totp`, 429 `too_many_attempts` (with `retry_after`). */
export async function login(credentials: Credentials): Promise<User> {
  const { user } = await apiRequest<UserResponse>("/auth/login", {
    method: "POST",
    body: credentials,
  })
  return user
}

export function logout(): Promise<void> {
  return apiRequest<void>("/auth/logout", { method: "POST" })
}

export function fetchInvite(token: string): Promise<InviteInfo> {
  return apiRequest<InviteInfo>(`/auth/invite/${encodeURIComponent(token)}`)
}

export function acceptInvite({
  token,
  password,
}: {
  token: string
  password: string
}): Promise<void> {
  return apiRequest<void>(`/auth/invite/${encodeURIComponent(token)}`, {
    method: "POST",
    body: { password },
  })
}

export function fetchAccountSessions(): Promise<AccountSession[]> {
  return apiRequest<AccountSession[]>("/account/sessions")
}

export function revokeAccountSession(id: string): Promise<void> {
  return apiRequest<void>(`/account/sessions/${encodeURIComponent(id)}`, {
    method: "DELETE",
  })
}

export function revokeOtherSessions(): Promise<{ revoked: number }> {
  return apiRequest<{ revoked: number }>("/account/sessions/revoke-others", {
    method: "POST",
  })
}

export function enrollTotp(): Promise<TotpEnrollment> {
  return apiRequest<TotpEnrollment>("/account/totp/enroll", { method: "POST" })
}

export function confirmTotp(
  code: string
): Promise<{ recovery_codes: string[] }> {
  return apiRequest<{ recovery_codes: string[] }>("/account/totp/confirm", {
    method: "POST",
    body: { code },
  })
}

export function disableTotp(password: string): Promise<void> {
  return apiRequest<void>("/account/totp/disable", {
    method: "POST",
    body: { password },
  })
}

export function changePassword(body: {
  current: string
  password: string
}): Promise<void> {
  return apiRequest<void>("/account/password", { method: "POST", body })
}

export async function stopImpersonation(): Promise<User> {
  const { user } = await apiRequest<UserResponse>(
    "/account/stop-impersonation",
    { method: "POST" }
  )
  return user
}

export async function impersonateCustomer(customerId: number): Promise<User> {
  const { user } = await apiRequest<UserResponse>(
    `/customers/${customerId}/impersonate`,
    { method: "POST" }
  )
  return user
}
