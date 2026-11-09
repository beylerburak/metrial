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
