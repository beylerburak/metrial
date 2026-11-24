import type { CustomerLogin } from "@/features/customers"

export type TeamRole = "admin" | "staff"

/** A panel user: same shape as a customer login, but an admin or staff member. */
export type TeamMember = CustomerLogin & { role: TeamRole }

export type NewTeamMember = {
  email: string
  name: string
  role: TeamRole
  /** Omit to get an invite link instead of setting a password. */
  password?: string
}
