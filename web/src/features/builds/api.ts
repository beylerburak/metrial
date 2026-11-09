import { apiRequest } from "@/lib/api-client"

import type { BuildsView, SiteBuild } from "./types"

export const siteBuildQueryKey = (domainId: number) =>
  ["site-build", domainId] as const

export const buildsQueryKey = ["builds"] as const

export function fetchSiteBuild(domainId: number): Promise<SiteBuild> {
  return apiRequest<SiteBuild>(`/domains/${domainId}/build`)
}

/** `null` resets to the default. Admin only. */
export function saveSiteBuild(
  domainId: number,
  memoryMb: number | null
): Promise<SiteBuild> {
  return apiRequest<SiteBuild>(`/domains/${domainId}/build`, {
    method: "PUT",
    body: { memory_mb: memoryMb },
  })
}

export function fetchBuilds(): Promise<BuildsView> {
  return apiRequest<BuildsView>("/builds")
}
