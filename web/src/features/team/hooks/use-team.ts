import { useQuery } from "@tanstack/react-query"

import {
  useLoginMutation,
  useSetLoginDisabled as useSetLoginDisabledFor,
} from "@/features/customers"

import { createTeamMember, fetchTeam, teamQueryKey } from "../api"

export function useTeam() {
  return useQuery({ queryKey: teamQueryKey, queryFn: fetchTeam })
}

export function useCreateTeamMember() {
  return useLoginMutation(teamQueryKey, createTeamMember)
}

export function useSetMemberDisabled() {
  return useSetLoginDisabledFor(teamQueryKey)
}
