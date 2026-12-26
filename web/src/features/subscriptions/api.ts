import { apiRequest } from "@/lib/api-client"

import type {
  ContainerTierChoice,
  NewSubscription,
  Subscription,
  SubscriptionChanges,
  SubscriptionDetail,
  SubscriptionHealth,
  SubscriptionStatusAction,
  TrustedLeftover,
} from "./types"

export const subscriptionsQueryKey = ["subscriptions"] as const

export const subscriptionQueryKey = (id: number) =>
  [...subscriptionsQueryKey, id] as const

export const subscriptionHealthQueryKey = (id: number) =>
  [...subscriptionQueryKey(id), "health"] as const

export function fetchSubscriptionHealth(
  id: number
): Promise<SubscriptionHealth> {
  return apiRequest<SubscriptionHealth>(`/subscriptions/${id}/health`)
}

export function fetchSubscriptions(): Promise<Subscription[]> {
  return apiRequest<Subscription[]>("/subscriptions")
}

export function fetchSubscription(id: number): Promise<SubscriptionDetail> {
  return apiRequest<SubscriptionDetail>(`/subscriptions/${id}`)
}

export function createSubscription(
  subscription: NewSubscription
): Promise<Subscription> {
  return apiRequest<Subscription>("/subscriptions", {
    method: "POST",
    body: subscription,
  })
}

export function updateSubscription(
  id: number,
  changes: SubscriptionChanges
): Promise<Subscription> {
  return apiRequest<Subscription>(`/subscriptions/${id}`, {
    method: "PATCH",
    body: changes,
  })
}

export function changeSubscriptionStatus(
  id: number,
  action: SubscriptionStatusAction
): Promise<Subscription> {
  return apiRequest<Subscription>(`/subscriptions/${id}/${action}`, {
    method: "POST",
  })
}

/** Deletes the subscription; `confirm` must equal its domain. */
export function deleteSubscription(id: number, confirm: string): Promise<void> {
  return apiRequest<void>(`/subscriptions/${id}`, {
    method: "DELETE",
    body: { confirm },
  })
}

/** Replaces the tags (admin only); the server lowercases, trims and dedupes them. */
export function updateSubscriptionTags(
  id: number,
  tags: string[]
): Promise<Subscription> {
  return apiRequest<Subscription>(`/subscriptions/${id}/tags`, {
    method: "PUT",
    body: { tags },
  })
}

/** Sets the subscription's own container tier (admin only); `409` while something needs more. */
export function updateSubscriptionContainerTier(
  id: number,
  tier: ContainerTierChoice,
  confirm: boolean
): Promise<Subscription> {
  return apiRequest<Subscription>(`/subscriptions/${id}/container-tier`, {
    method: "PUT",
    body: { tier, confirm },
  })
}

/** What an admin is shown before making the subscription `trusted`. */
export function fetchTrustedLeftovers(
  id: number
): Promise<{ remaining: TrustedLeftover[] }> {
  return apiRequest(`/subscriptions/${id}/container-tier`)
}
