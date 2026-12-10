export type LogRange = "1h" | "6h" | "24h" | "7d"

export type LogKind = "access" | "error"

/** One matching line of `GET /api/logs/search`, newest first. */
export type LogLine = {
  time: string
  site: string
  subscription_id: number
  kind: LogKind
  status: number | null
  method: string | null
  path: string | null
  ip: string | null
  bytes: number | null
  ua: string | null
  /** Error log lines: nginx's message without its process and connection numbers. */
  message: string | null
  level: string | null
  raw: string
}

export type LogBucket = {
  start: string
  s2xx: number
  s3xx: number
  s4xx: number
  s5xx: number
  error: number
}

export type LogSearch = {
  lines: LogLine[]
  histogram: LogBucket[]
  bucket_seconds: number
  from: string
  to: string
  scanned_bytes: number
  files: number
  /**
   * `limit`: more lines match (ask again with `before`); `scan_limit`, `time_limit`: the byte
   * budget or the time ran out before the start of the window.
   */
  truncated: "limit" | "scan_limit" | "time_limit" | null
  next_before: string | null
}

export type LogSearchParams = {
  q: string
  range: LogRange
  /** A narrowed window (a clicked bar); replaces `range`. */
  from?: string
  to?: string
  before?: string
  limit?: number
}
