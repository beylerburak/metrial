import { apiRequest } from "@/lib/api-client"

import type { App, AppLogs, ProcessChange, RuntimeChange } from "./types"

/** Under the domains key, so adding or removing a domain refreshes the runtimes too. */
export const appsQueryKey = (subscriptionId: number) =>
  ["domains", subscriptionId, "apps"] as const

export const appLogsQueryKey = (domainId: number) =>
  ["app-logs", domainId] as const

export function fetchApps(subscriptionId: number): Promise<App[]> {
  return apiRequest<App[]>(`/subscriptions/${subscriptionId}/apps`)
}

export function setRuntime(
  domainId: number,
  change: RuntimeChange
): Promise<App> {
  return apiRequest<App>(`/domains/${domainId}/app`, {
    method: "PUT",
    body: change,
  })
}

export type AppVerb = "start" | "stop" | "restart"

export function controlApp(domainId: number, verb: AppVerb): Promise<App> {
  return apiRequest<App>(`/domains/${domainId}/app/${verb}`, {
    method: "POST",
  })
}

export function fetchAppLogs(domainId: number): Promise<AppLogs> {
  return apiRequest<AppLogs>(`/domains/${domainId}/app/logs?lines=300`)
}

export const processLogsQueryKey = (domainId: number, name: string) =>
  ["app-logs", domainId, "process", name] as const

const processPath = (domainId: number, name: string) =>
  `/domains/${domainId}/app/processes/${encodeURIComponent(name)}`

/** Creates or updates a process by name. */
export function setProcess(
  domainId: number,
  name: string,
  change: ProcessChange
): Promise<App> {
  return apiRequest<App>(processPath(domainId, name), {
    method: "PUT",
    body: change,
  })
}

export function removeProcess(domainId: number, name: string): Promise<App> {
  return apiRequest<App>(processPath(domainId, name), { method: "DELETE" })
}

export function controlProcess(
  domainId: number,
  name: string,
  verb: AppVerb
): Promise<App> {
  return apiRequest<App>(`${processPath(domainId, name)}/${verb}`, {
    method: "POST",
  })
}

export function fetchProcessLogs(
  domainId: number,
  name: string
): Promise<AppLogs> {
  return apiRequest<AppLogs>(`${processPath(domainId, name)}/logs?lines=300`)
}
