import { ApiError, apiRequest, type ApiErrorBody } from "@/lib/api-client"

import type { PhpUpdate, PhpView } from "./types"

export const phpQueryKey = (subscriptionId: number) =>
  ["php", subscriptionId] as const

/** A 400 that names the form field it belongs to. */
export class PhpFieldError extends ApiError {
  readonly field: string

  constructor(field: string, message: string) {
    super(400, message)
    this.field = field
  }
}

export function fetchPhp(subscriptionId: number): Promise<PhpView> {
  return apiRequest<PhpView>(`/subscriptions/${subscriptionId}/php`)
}

export async function updatePhp(
  subscriptionId: number,
  update: PhpUpdate
): Promise<PhpView> {
  const response = await fetch(`/api/subscriptions/${subscriptionId}/php`, {
    method: "PUT",
    credentials: "same-origin",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(update),
  })
  if (response.ok) {
    return (await response.json()) as PhpView
  }
  let body: ApiErrorBody = {}
  try {
    body = (await response.json()) as typeof body
  } catch {
    // Not JSON.
  }
  const message = body.error ?? response.statusText
  if (response.status === 400 && body.field) {
    throw new PhpFieldError(body.field, message)
  }
  throw new ApiError(response.status, message, body)
}
