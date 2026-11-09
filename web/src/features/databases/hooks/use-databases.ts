import { useQuery } from "@tanstack/react-query"

import {
  databaseEnginesQueryKey,
  databasesQueryKey,
  fetchAllDatabases,
  fetchDatabaseEngines,
  fetchDatabases,
  subscriptionDatabasesQueryKey,
} from "../api"

export function useDatabaseEngines() {
  return useQuery({
    queryKey: databaseEnginesQueryKey,
    queryFn: fetchDatabaseEngines,
    staleTime: 5 * 60 * 1000,
  })
}

export function useSubscriptionDatabases(subscriptionId: number) {
  return useQuery({
    queryKey: subscriptionDatabasesQueryKey(subscriptionId),
    queryFn: () => fetchDatabases(subscriptionId),
  })
}

export function useAllDatabases() {
  return useQuery({
    queryKey: [...databasesQueryKey, "all"],
    queryFn: fetchAllDatabases,
  })
}
