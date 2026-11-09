export type CloudflareView = {
  enabled: boolean
  auto_refresh: boolean
  header: string
  source: "shipped" | "fetched"
  shipped_version: string
  ranges_v4: string[]
  ranges_v6: string[]
  refreshed_at: string | null
  refresh_attempted_at: string | null
  refresh_error: string | null
  applied_at: string | null
  apply_error: string | null
  config_path: string
}

export type CloudflareSettings = {
  enabled?: boolean
  auto_refresh?: boolean
}
