export type Role = "admin" | "staff" | "customer"

export type Impersonation = {
  customer_id: number
  customer_name: string
}

/**
 * The signed-in user. `role` and `customer_id` are the effective ones: while an admin
 * impersonates a customer they describe the customer, `impersonating` is set and
 * `email`/`name` stay the admin's.
 */
export type User = {
  id: number
  email: string
  name: string
  role: Role
  customer_id: number | null
  customer_name: string | null
  totp_enabled: boolean
  impersonating: Impersonation | null
}

export type Credentials = {
  email: string
  password: string
  /** 6-digit code or a recovery code; only sent once the server asked for it. */
  totp?: string
}

export type InviteInfo = {
  email: string
  name: string
  purpose: "invite" | "reset"
}

export type AccountSession = {
  id: string
  created_at: string
  last_seen_at: string | null
  ip: string | null
  user_agent: string | null
  current: boolean
}

export type TotpEnrollment = {
  secret: string
  otpauth_url: string
  /** SVG markup of the QR code. */
  qr_svg: string
}
