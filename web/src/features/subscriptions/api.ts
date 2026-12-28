import { apiRequest } from "@/lib/api-client"

import type {
  ContainerTierChoice,
  FeatureKey,
  NewSubscription,
  OwnLimits,
  ProjectRow,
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
  return apiRequest<SubscriptionHealth>(`/projects/${id}/health`)
}

export function fetchSubscriptions(): Promise<ProjectRow[]> {
  return apiRequest<ProjectRow[]>("/projects")
}

export function fetchSubscription(id: number): Promise<SubscriptionDetail> {
  return apiRequest<SubscriptionDetail>(`/projects/${id}`)
}

export function createSubscription(
  subscription: NewSubscription
): Promise<Subscription> {
  return apiRequest<Subscription>("/projects", {
    method: "POST",
    body: subscription,
  })
}

export function updateSubscription(
  id: number,
  changes: SubscriptionChanges
): Promise<Subscription> {
  return apiRequest<Subscription>(`/projects/${id}`, {
    method: "PATCH",
    body: changes,
  })
}

export function changeSubscriptionStatus(
  id: number,
  action: SubscriptionStatusAction
): Promise<Subscription> {
  return apiRequest<Subscription>(`/projects/${id}/${action}`, {
    method: "POST",
  })
}

/** Deletes the subscription; `confirm` must equal its domain. */
export function deleteSubscription(id: number, confirm: string): Promise<void> {
  return apiRequest<void>(`/projects/${id}`, {
    method: "DELETE",
    body: { confirm },
  })
}

/** Replaces the tags (admin only); the server lowercases, trims and dedupes them. */
export function updateSubscriptionTags(
  id: number,
  tags: string[]
): Promise<Subscription> {
  return apiRequest<Subscription>(`/projects/${id}/tags`, {
    method: "PUT",
    body: { tags },
  })
}

/** Replaces the optional parts an own project shows. */
export function updateFeatures(
  id: number,
  features: FeatureKey[]
): Promise<SubscriptionDetail> {
  return apiRequest<SubscriptionDetail>(`/projects/${id}/features`, {
    method: "PUT",
    body: { features },
  })
}

/** Changes the project's own limits; a field that is left out stays. */
export function updateLimits(
  id: number,
  changes: Partial<OwnLimits>
): Promise<SubscriptionDetail> {
  return apiRequest<SubscriptionDetail>(`/projects/${id}/limits`, {
    method: "PUT",
    body: changes,
  })
}

/** Sets the subscription's own container tier (admin only); `409` while something needs more. */
export function updateSubscriptionContainerTier(
  id: number,
  tier: ContainerTierChoice,
  confirm: boolean
): Promise<Subscription> {
  return apiRequest<Subscription>(`/projects/${id}/container-tier`, {
    method: "PUT",
    body: { tier, confirm },
  })
}

/** Hides the project from staff, or shows it again (admin only). */
export function updateSubscriptionAdminOnly(
  id: number,
  enabled: boolean,
  confirm: boolean
): Promise<Subscription> {
  return apiRequest<Subscription>(`/projects/${id}/admin-only`, {
    method: "PUT",
    body: { enabled, confirm },
  })
}

/** What an admin is shown before hiding the project from staff. */
export function fetchAdminOnlyLeftovers(
  id: number
): Promise<{ remaining: TrustedLeftover[] }> {
  return apiRequest(`/projects/${id}/admin-only`)
}

/** What an admin is shown before making the subscription `trusted`. */
export function fetchTrustedLeftovers(
  id: number
): Promise<{ remaining: TrustedLeftover[] }> {
  return apiRequest(`/projects/${id}/container-tier`)
}
