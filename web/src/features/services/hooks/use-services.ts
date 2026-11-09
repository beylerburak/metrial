import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"

import { actionsQueryKey } from "@/features/activity"

import {
  fetchServices,
  runServiceAction,
  servicesQueryKey,
  testServiceConfig,
} from "../api"

export function useServices() {
  return useQuery({ queryKey: servicesQueryKey, queryFn: fetchServices })
}

/** Start/stop/restart/reload; the caller shows the toast or the error. */
export function useServiceAction() {
  const queryClient = useQueryClient()

  return useMutation({
    mutationFn: runServiceAction,
    onSettled: () => {
      void queryClient.invalidateQueries({ queryKey: servicesQueryKey })
      void queryClient.invalidateQueries({ queryKey: actionsQueryKey })
    },
  })
}

export function useConfigTest() {
  const queryClient = useQueryClient()

  return useMutation({
    mutationFn: testServiceConfig,
    onSettled: () => {
      void queryClient.invalidateQueries({ queryKey: actionsQueryKey })
    },
  })
}
