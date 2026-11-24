import { apiRequest } from "@/lib/api-client"
import type { LoginInvite } from "@/features/customers"

import type { NewTeamMember, TeamMember } from "./types"

export const teamQueryKey = ["team"] as const

export function fetchTeam(): Promise<TeamMember[]> {
  return apiRequest<TeamMember[]>("/team")
}

/** Without `password` the answer carries an invite link (also emailed when SMTP works). */
export function createTeamMember(member: NewTeamMember): Promise<{
  user: TeamMember
  invite: LoginInvite | null
}> {
  return apiRequest("/team", { method: "POST", body: member })
}
