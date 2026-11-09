import { useMutation, useQuery } from "@tanstack/react-query"

import { actionsQueryKey } from "@/features/activity"
import { useMessages } from "@/i18n"
import { useCreateMutation } from "@/lib/use-create-mutation"
import { useRecordMutation } from "@/lib/use-record-mutation"

import {
  createMailHost,
  createMailSource,
  createRemoteDomain,
  cutoverRemoteDomain,
  fetchMailHosts,
  fetchMailSources,
  fetchRemoteDomain,
  fetchRemoteDomains,
  importMailHost,
  issueMailHost,
  mailHostsQueryKey,
  mailSourcesQueryKey,
  remoteDomainsQueryKey,
  removeMailHost,
  removeMailSource,
  removeRemoteDomain,
  rollbackRemoteDomain,
  testMailSource,
  updateMailSource,
  updateRemoteDomain,
  uploadMailHost,
} from "../migration-api"
import { mailQueryKey } from "../api"
import { migrationMessages } from "../migration-messages"
import type { RemoteDomain } from "../migration-types"
import { useQueryClient } from "@tanstack/react-query"

const POLL_MS = 2000

export const busy = (d: { state: string }) =>
  d.state === "syncing" || d.state === "final"

export function useMailHosts() {
  return useQuery({ queryKey: mailHostsQueryKey, queryFn: fetchMailHosts })
}

export function useMailSources() {
  return useQuery({ queryKey: mailSourcesQueryKey, queryFn: fetchMailSources })
}

/** Polls every 2 seconds while a domain is being copied. */
export function useRemoteDomains() {
  return useQuery({
    queryKey: remoteDomainsQueryKey,
    queryFn: fetchRemoteDomains,
    refetchInterval: (q) => (q.state.data?.some(busy) ? POLL_MS : false),
  })
}

export function useRemoteDomain(id: number | null) {
  return useQuery({
    queryKey: [...remoteDomainsQueryKey, id],
    queryFn: () => fetchRemoteDomain(id as number),
    enabled: id !== null,
    refetchInterval: (q) =>
      q.state.data && busy(q.state.data) ? POLL_MS : false,
  })
}

export function useMailHostMutations() {
  const t = useMessages(migrationMessages).hosts.toasts
  const refresh = [mailHostsQueryKey, actionsQueryKey]
  return {
    create: useCreateMutation({
      mutationFn: createMailHost,
      queryKey: mailHostsQueryKey,
      alsoInvalidate: [actionsQueryKey],
      successMessage: (h) => t.created(h.name),
    }),
    remove: useRecordMutation({
      mutationFn: removeMailHost,
      invalidate: refresh,
      successMessage: (h) => t.removed(h.name),
    }),
    issue: useRecordMutation({
      mutationFn: ({ id, provider }: { id: number; provider?: number }) =>
        issueMailHost(id, provider),
      invalidate: refresh,
      successMessage: (h) => t.issued(h.name),
    }),
    upload: useRecordMutation({
      mutationFn: ({
        id,
        ...input
      }: {
        id: number
        key_pem: string
        chain_pem: string
      }) => uploadMailHost(id, input),
      invalidate: refresh,
      successMessage: (h) => t.uploaded(h.name),
    }),
    importCert: useRecordMutation({
      mutationFn: ({ id, source }: { id: number; source: number }) =>
        importMailHost(id, source),
      invalidate: refresh,
      successMessage: (h) => t.imported(h.name),
    }),
  }
}

export function useMailSourceMutations() {
  const t = useMessages(migrationMessages).sources.toasts
  const refresh = [mailSourcesQueryKey, actionsQueryKey]
  const queryClient = useQueryClient()
  return {
    create: useCreateMutation({
      mutationFn: createMailSource,
      queryKey: mailSourcesQueryKey,
      alsoInvalidate: [actionsQueryKey],
      successMessage: (s) => t.created(s.name),
    }),
    update: useRecordMutation({
      mutationFn: ({
        id,
        changes,
      }: {
        id: number
        changes: Parameters<typeof updateMailSource>[1]
      }) => updateMailSource(id, changes),
      invalidate: [...refresh, remoteDomainsQueryKey],
      successMessage: (s) => t.saved(s.name),
    }),
    remove: useRecordMutation({
      mutationFn: removeMailSource,
      invalidate: refresh,
      successMessage: (s) => t.removed(s.name),
    }),
    /** The caller shows the toast: a failed check is the interesting outcome. */
    test: useMutation({
      mutationFn: testMailSource,
      onSettled: () => {
        void queryClient.invalidateQueries({ queryKey: actionsQueryKey })
      },
    }),
  }
}

export function useRemoteDomainMutations() {
  const t = useMessages(migrationMessages).remote.toasts
  const refresh = [remoteDomainsQueryKey, mailSourcesQueryKey, actionsQueryKey]
  const queryClient = useQueryClient()
  // The subscription Mail tab shows the migration state of each domain.
  const refreshMail = () =>
    void queryClient.invalidateQueries({ queryKey: mailQueryKey })
  return {
    create: useCreateMutation({
      mutationFn: createRemoteDomain,
      queryKey: remoteDomainsQueryKey,
      alsoInvalidate: [mailSourcesQueryKey, actionsQueryKey],
      successMessage: (d: RemoteDomain) => t.created(d.name),
    }),
    update: useRecordMutation({
      mutationFn: ({ id, source }: { id: number; source: number }) =>
        updateRemoteDomain(id, source),
      invalidate: refresh,
      successMessage: (d) => t.saved(d.name),
    }),
    remove: useRecordMutation({
      mutationFn: ({ id, name }: { id: number; name: string }) =>
        removeRemoteDomain(id, name),
      invalidate: refresh,
      successMessage: (d) => t.removed(d.name),
      onSuccess: refreshMail,
    }),
    cutover: useRecordMutation({
      mutationFn: cutoverRemoteDomain,
      invalidate: refresh,
      successMessage: (r) => t.cutover(r.domain.name),
      onSuccess: refreshMail,
    }),
    rollback: useRecordMutation({
      mutationFn: ({ id, name }: { id: number; name: string }) =>
        rollbackRemoteDomain(id, name),
      invalidate: refresh,
      successMessage: (d) => t.rolledBack(d.name),
      onSuccess: refreshMail,
    }),
  }
}
