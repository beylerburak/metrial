import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"

import { actionsQueryKey } from "@/features/activity"
import { useMessages } from "@/i18n"
import { useCreateMutation } from "@/lib/use-create-mutation"
import { useRecordMutation } from "@/lib/use-record-mutation"

import {
  createDnsProvider,
  dnsProvidersQueryKey,
  fetchDnsProviders,
  removeDnsProvider,
  testDnsProvider,
  updateDnsProvider,
} from "../api"
import { dnsProvidersMessages } from "../messages"

/** Admin only: customers cannot list providers, so pass `enabled: false` for them. */
export function useDnsProviders(enabled = true) {
  return useQuery({
    queryKey: dnsProvidersQueryKey,
    queryFn: fetchDnsProviders,
    enabled,
  })
}

export function useCreateDnsProvider() {
  const t = useMessages(dnsProvidersMessages)

  return useCreateMutation({
    mutationFn: createDnsProvider,
    queryKey: dnsProvidersQueryKey,
    alsoInvalidate: [actionsQueryKey],
    successMessage: (p) => t.created(p.name),
  })
}

export function useUpdateDnsProvider() {
  const t = useMessages(dnsProvidersMessages)

  return useRecordMutation({
    mutationFn: updateDnsProvider,
    invalidate: [dnsProvidersQueryKey, actionsQueryKey],
    successMessage: (p) => t.saved(p.name),
  })
}

export function useRemoveDnsProvider() {
  const t = useMessages(dnsProvidersMessages)

  return useRecordMutation({
    mutationFn: removeDnsProvider,
    invalidate: [dnsProvidersQueryKey, actionsQueryKey],
    successMessage: (p) => t.removed(p.name),
  })
}

/** The caller shows the toast: a failed test is the interesting outcome. */
export function useTestDnsProvider() {
  const queryClient = useQueryClient()

  return useMutation({
    mutationFn: testDnsProvider,
    onSettled: () => {
      void queryClient.invalidateQueries({ queryKey: actionsQueryKey })
    },
  })
}
