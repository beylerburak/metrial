export type Customer = {
  id: number
  name: string
  email: string
  phone: string | null
  company: string | null
  notes: string | null
  created_at: string
}

/** Empty optional fields are sent as empty strings and stored as null. */
export type NewCustomer = Pick<Customer, "name" | "email"> & {
  phone?: string
  company?: string
  notes?: string
}

/** The customer plus their subscriptions, in the shape of the subscriptions list. */
export type CustomerDetail<TSubscription = unknown> = Customer & {
  subscriptions: TSubscription[]
}

/** A login that belongs to a customer. */
export type CustomerLogin = {
  id: number
  email: string
  name: string
  role: string
  customer_id: number | null
  disabled: boolean
  totp_enabled: boolean
  has_password: boolean
  created_at: string
  last_login_at: string | null
}

/** One-time link for a login to set its password; also emailed when SMTP is configured. */
export type LoginInvite = {
  token: string
  /** App path, e.g. `/invite/<token>`; prefix it with the origin. */
  path: string
  expires_at: string
  /** The panel emailed the link to the login (SMTP configured). */
  emailed?: boolean
  /** Why the email could not be sent (SMTP configured but failing). */
  email_error?: string | null
}

export type NewLogin = {
  email: string
  name: string
  /** Omit to get an invite link instead of setting a password. */
  password?: string
}
