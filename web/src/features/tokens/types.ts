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
  /** The panel user (admin or staff) who owns the token; `null` for older tokens. */
  user_id: number | null
  user_email: string | null
}

export type TokenExpiry = "never" | "30d" | "90d" | "1y"

/** An own token (account page): a name and an expiry only, scoped to the signed-in user. */
export type NewAccountToken = { name: string; expires?: TokenExpiry | string }

/** Returned once at creation; `token` is never shown again. */
export type CreatedToken = ApiToken & { token: string }

export type NewToken = {
  name: string
  customer_id?: number | null
  expires?: TokenExpiry
}
