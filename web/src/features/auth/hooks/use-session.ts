import { useQuery } from "@tanstack/react-query"

import { fetchCurrentUser } from "../api"
import { sessionQueryKey } from "../query-keys"

export function useSession() {
  return useQuery({
    queryKey: sessionQueryKey,
    queryFn: fetchCurrentUser,
    staleTime: Infinity,
  })
}

export function useCurrentUser() {
  const { data } = useSession()
  if (!data) {
    throw new Error("useCurrentUser must be used inside an authenticated route")
  }
  return data
}
