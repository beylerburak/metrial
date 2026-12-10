import { apiRequest } from "@/lib/api-client"

import type { SiteMap } from "./types"

export const siteMapQueryKey = (subscriptionId: number) =>
  ["site-map", subscriptionId] as const

export function fetchSiteMap(subscriptionId: number): Promise<SiteMap> {
  return apiRequest<SiteMap>(`/subscriptions/${subscriptionId}/map`)
}
