export type TrafficHour = {
  domain_id: number
  hour: string
  requests: number
  bytes: number
  statuses: number[]
  bots: number
  humans: number
  unique_ips: number
  paths: Record<string, number>
  referrers: Record<string, number>
}
export type Resource = {
  sampled_at: string
  cpu_percent: number
  memory_bytes: number
}
export type UptimeConfig = {
  enabled: boolean
  https: boolean
  expected_status: number
  timeout_ms: number
}
export type Uptime = {
  config: UptimeConfig
  results: {
    checked_at: string
    up: boolean
    status: number | null
    response_ms: number
  }[]
}

export type MonitorMetric =
  | "cpu_percent"
  | "memory_percent"
  | "disk_percent"
  | "http_5xx_percent"
  | "uptime_down_minutes"
export type MonitorState = "ok" | "firing" | "no_data"
/** A threshold alert of a subscription (admin and staff only). */
export type Monitor = {
  id: number
  subscription_id: number
  metric: MonitorMetric
  threshold: number
  duration_minutes: number
  enabled: boolean
  state: MonitorState
  firing_since: string | null
  last_value: number | null
  last_evaluated_at: string | null
  created_at: string
  updated_at: string
}
export type NewMonitor = {
  metric: MonitorMetric
  threshold: number
  duration_minutes: number
  enabled: boolean
}
export type MonitorChanges = {
  threshold?: number
  duration_minutes?: number
  enabled?: boolean
}
