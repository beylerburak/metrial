import { apiRequest } from "@/lib/api-client"

import type { CronChanges, CronJob, CronRun, NewCronJob } from "./types"

export const cronQueryKey = (subscriptionId: number) =>
  ["cron", subscriptionId] as const

export const cronRunsQueryKey = (jobId: number) => ["cron-runs", jobId] as const

export function fetchCronJobs(subscriptionId: number): Promise<CronJob[]> {
  return apiRequest<CronJob[]>(`/subscriptions/${subscriptionId}/cron`)
}

export function createCronJob(
  subscriptionId: number,
  job: NewCronJob
): Promise<CronJob> {
  return apiRequest<CronJob>(`/subscriptions/${subscriptionId}/cron`, {
    method: "POST",
    body: job,
  })
}

export function updateCronJob(
  id: number,
  changes: CronChanges
): Promise<CronJob> {
  return apiRequest<CronJob>(`/cron/${id}`, { method: "PATCH", body: changes })
}

export function setCronJobEnabled(
  id: number,
  enabled: boolean
): Promise<CronJob> {
  return apiRequest<CronJob>(`/cron/${id}/${enabled ? "enable" : "disable"}`, {
    method: "POST",
  })
}

export function runCronJob(id: number): Promise<CronJob> {
  return apiRequest<CronJob>(`/cron/${id}/run`, { method: "POST" })
}

export function removeCronJob(id: number): Promise<void> {
  return apiRequest<void>(`/cron/${id}`, { method: "DELETE" })
}

export function fetchCronRuns(id: number): Promise<CronRun[]> {
  return apiRequest<CronRun[]>(`/cron/${id}/runs?limit=20`)
}
