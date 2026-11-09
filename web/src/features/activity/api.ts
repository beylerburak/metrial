import { apiRequest } from "@/lib/api-client"

import type { ActionFilters, ActionsPage } from "./types"

/** Prefix of every activity query; invalidate it after any action that gets logged. */
export const actionsQueryKey = ["actions"] as const

export function actionsFilterKey(filters: ActionFilters) {
  return [...actionsQueryKey, filters] as const
}

export function fetchActions(
  filters: ActionFilters,
  before?: number
): Promise<ActionsPage> {
  const params = new URLSearchParams()
  if (filters.subscriptionId !== undefined) {
    params.set("subscription_id", String(filters.subscriptionId))
  }
  if (filters.customerId !== undefined) {
    params.set("customer_id", String(filters.customerId))
  }
  if (filters.action) params.set("action", filters.action)
  if (filters.actor) params.set("actor", filters.actor)
  if (filters.limit !== undefined) params.set("limit", String(filters.limit))
  if (before !== undefined) params.set("before", String(before))
  const query = params.toString()
  return apiRequest<ActionsPage>(`/actions${query ? `?${query}` : ""}`)
}
