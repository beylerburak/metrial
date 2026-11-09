import { apiRequest } from "@/lib/api-client"

import type { NewPlan, PhpVersions, Plan } from "./types"

export const plansQueryKey = ["plans"] as const

export function fetchPlans(): Promise<Plan[]> {
  return apiRequest<Plan[]>("/plans")
}

export function createPlan(plan: NewPlan): Promise<Plan> {
  return apiRequest<Plan>("/plans", { method: "POST", body: plan })
}

export function updatePlan({
  id,
  ...plan
}: NewPlan & { id: number }): Promise<Plan> {
  return apiRequest<Plan>(`/plans/${id}`, { method: "PUT", body: plan })
}

/** `409` while subscriptions use the plan. */
export function deletePlan(id: number): Promise<void> {
  return apiRequest<void>(`/plans/${id}`, { method: "DELETE" })
}

export const phpVersionsQueryKey = ["php-versions"] as const

export function fetchPhpVersions(): Promise<PhpVersions> {
  return apiRequest<PhpVersions>("/php/versions")
}
