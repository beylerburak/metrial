export type ApiToken = {
  id: number
  name: string
  created_at: string
  last_used_at: string | null
  /** `null`: admin token; else the customer it is scoped to. */
  customer_id: number | null
  /** Last 4 characters of the token; `null` for tokens created before hints existed. */
  hint: string | null
  /** `null`: never expires. */
  expires_at: string | null
  /** A disabled token is rejected like an unknown one. */
  enabled: boolean
}

export type TokenExpiry = "never" | "30d" | "90d" | "1y"

/** Returned once at creation; `token` is never shown again. */
export type CreatedToken = ApiToken & { token: string }

export type NewToken = {
  name: string
  customer_id?: number | null
  expires?: TokenExpiry
}
