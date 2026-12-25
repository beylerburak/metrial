import { apiRequest } from "@/lib/api-client"

import type {
  Connected,
  Discovery,
  ImportOptions,
  ImportPlan,
  NewSource,
  RunSummary,
  RunView,
  SourceView,
  StartResult,
} from "./types"

export const sourcesQueryKey = ["import", "sources"] as const
export const runsQueryKey = ["import", "runs"] as const
export const discoveryQueryKey = (sourceId: number) =>
  ["import", "discovery", sourceId] as const
export const runQueryKey = (id: number) => ["import", "run", id] as const

export function fetchSources(): Promise<SourceView[]> {
  return apiRequest<SourceView[]>("/import/sources")
}

export function connectSource(input: NewSource): Promise<Connected> {
  return apiRequest<Connected>("/import/sources", {
    method: "POST",
    body: input,
  })
}

export function testSource(id: number): Promise<Connected> {
  return apiRequest<Connected>(`/import/sources/${id}/test`, {
    method: "POST",
  })
}

export function removeSource(id: number): Promise<SourceView> {
  return apiRequest<SourceView>(`/import/sources/${id}`, { method: "DELETE" })
}

export function fetchDiscovery(id: number): Promise<Discovery> {
  return apiRequest<Discovery>(`/import/sources/${id}/discovery`)
}

export function discoverSource(id: number): Promise<Discovery> {
  return apiRequest<Discovery>(`/import/sources/${id}/discover`, {
    method: "POST",
  })
}

export function fetchPlan({
  sourceId,
  key,
  options,
}: {
  sourceId: number
  key: string
  options?: ImportOptions
}): Promise<ImportPlan> {
  return apiRequest<ImportPlan>(`/import/sources/${sourceId}/plan`, {
    method: "POST",
    body: { key, options },
  })
}

export function startRuns({
  sourceId,
  keys,
  approved,
  options,
}: {
  sourceId: number
  keys: string[]
  /** Key -> digest of the plan that was shown. */
  approved: Record<string, string>
  options?: ImportOptions
}): Promise<StartResult[]> {
  return apiRequest<StartResult[]>(`/import/sources/${sourceId}/runs`, {
    method: "POST",
    body: { keys, approved, options },
  })
}

export function fetchRuns(sourceId?: number): Promise<RunSummary[]> {
  return apiRequest<RunSummary[]>(
    sourceId === undefined
      ? "/import/runs"
      : `/import/runs?source_id=${sourceId}`
  )
}

export function fetchRun(id: number): Promise<RunView> {
  return apiRequest<RunView>(`/import/runs/${id}`)
}

export function cancelRun(id: number): Promise<RunSummary> {
  return apiRequest<RunSummary>(`/import/runs/${id}/cancel`, {
    method: "POST",
  })
}

export function resumeRun(id: number): Promise<RunView> {
  return apiRequest<RunView>(`/import/runs/${id}/resume`, { method: "POST" })
}
