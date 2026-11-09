import { apiRequest } from "@/lib/api-client"
import type { TrafficHour, Resource, Uptime, UptimeConfig } from "./types"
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
