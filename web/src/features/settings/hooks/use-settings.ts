import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"

import { actionsQueryKey } from "@/features/activity"

import {
  fetchNetwork,
  fetchSettings,
  networkQueryKey,
  sendSmtpTest,
  settingsQueryKey,
  updateSettings,
} from "../api"

export function useSettings({ enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    queryKey: settingsQueryKey,
    queryFn: fetchSettings,
    enabled,
  })
}

/** Public addresses, interface addresses and the mail host name (with a DNS lookup). */
export function useNetwork() {
  return useQuery({ queryKey: networkQueryKey, queryFn: fetchNetwork })
}

/** Saves overrides; the answer is the new view, so the cache is set directly. */
export function useUpdateSettings() {
  const queryClient = useQueryClient()

  return useMutation({
    mutationFn: updateSettings,
    onSuccess: (view) => {
      queryClient.setQueryData(settingsQueryKey, view)
      void queryClient.invalidateQueries({ queryKey: networkQueryKey })
      void queryClient.invalidateQueries({ queryKey: actionsQueryKey })
    },
  })
}

export function useSmtpTest() {
  const queryClient = useQueryClient()

  return useMutation({
    mutationFn: sendSmtpTest,
    onSettled: () => {
      void queryClient.invalidateQueries({ queryKey: actionsQueryKey })
    },
  })
}
