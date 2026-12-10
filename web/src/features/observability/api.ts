import { apiRequest } from "@/lib/api-client"
import type {
  Monitor,
  MonitorChanges,
  NewMonitor,
  TrafficHour,
  Resource,
  Uptime,
  UptimeConfig,
} from "./types"
export const stats = (id: number, days: number, domain?: number) =>
  apiRequest<TrafficHour[]>(
    `/subscriptions/${id}/stats?days=${days}${domain ? `&domain=${domain}` : ""}`
  )
export const resources = (id: number) =>
  apiRequest<Resource[]>(`/subscriptions/${id}/resources`)
export const uptime = (id: number) =>
  apiRequest<Uptime>(`/domains/${id}/uptime`)
export const configure = (id: number, body: UptimeConfig) =>
  apiRequest<Uptime>(`/domains/${id}/uptime`, { method: "PUT", body })
export const logs = (id: number, query: string) =>
  apiRequest<{ lines: string[] }>(`/domains/${id}/logs?${query}`)

export const monitorsQueryKey = (subscriptionId: number) =>
  ["monitors", subscriptionId] as const
export const fetchMonitors = (subscriptionId: number) =>
  apiRequest<Monitor[]>(`/subscriptions/${subscriptionId}/monitors`)
export const createMonitor = (subscriptionId: number, body: NewMonitor) =>
  apiRequest<Monitor>(`/subscriptions/${subscriptionId}/monitors`, {
    method: "POST",
    body,
  })
export const updateMonitor = (id: number, body: MonitorChanges) =>
  apiRequest<Monitor>(`/monitors/${id}`, { method: "PATCH", body })
export const removeMonitor = (id: number) =>
  apiRequest<Monitor>(`/monitors/${id}`, { method: "DELETE" })
