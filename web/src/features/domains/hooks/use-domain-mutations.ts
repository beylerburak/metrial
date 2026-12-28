import { useMutation, useQueryClient } from "@tanstack/react-query"
import { toast } from "sonner"

import { actionsQueryKey } from "@/features/activity"
import { useMessages } from "@/i18n"

import {
  addDomain,
  certificatesQueryKey,
  configureSsl,
  dnsQueryKey,
  domainsQueryKey,
  issueCertificate,
  issueWildcard,
  probeCertificate,
  publishPrivateDns,
  selfSignedCertificate,
  setDomainPrivate,
  removeCertificate,
  removeDomain,
  updateDomain,
  uploadCertificate,
  verifyWildcard,
} from "../api"
import { domainsMessages } from "../messages"
import type {
  Domain,
  DomainUpdate,
  IssueOptions,
  NewDomain,
  SslOptions,
} from "../types"

/**
 * Refreshes the domain list, the certificate overview and the activity log; everything when the
 * main domain changed, because sites, builds and lists are shown by its name.
 */
function useRefresh(subscriptionId: number) {
  const queryClient = useQueryClient()
  return (changed?: Domain) => {
    if (changed?.kind === "main") {
      void queryClient.invalidateQueries()
      return
    }
    for (const queryKey of [
      domainsQueryKey(subscriptionId),
      certificatesQueryKey,
      actionsQueryKey,
    ]) {
      void queryClient.invalidateQueries({ queryKey })
    }
  }
}

export function useAddDomain(subscriptionId: number) {
  const refresh = useRefresh(subscriptionId)
  const t = useMessages(domainsMessages)
  return useMutation({
    mutationFn: (domain: NewDomain) => addDomain(subscriptionId, domain),
    onSuccess: (domain) => {
      refresh(domain)
      toast.success(t.form.added(domain.name))
    },
  })
}

export function useRemoveDomain(subscriptionId: number) {
  const refresh = useRefresh(subscriptionId)
  const t = useMessages(domainsMessages)
  return useMutation({
    mutationFn: (domain: Domain) => removeDomain(domain),
    onSuccess: (_, domain) => {
      refresh(domain)
      toast.success(t.removeDialog.removed)
    },
  })
}

/** Changes an existing domain (`www`); also refreshes its DNS check (the records change). */
export function useUpdateDomain(domain: Domain) {
  const refresh = useRefresh(domain.subscription_id)
  const queryClient = useQueryClient()
  const t = useMessages(domainsMessages)
  return useMutation({
    mutationFn: (update: DomainUpdate) => updateDomain(domain.id, update),
    onSuccess: () => {
      refresh()
      void queryClient.invalidateQueries({ queryKey: dnsQueryKey(domain.id) })
      toast.success(t.ssl.saved)
    },
  })
}

/** Private on or off; other domains may follow, so the whole list is read again. */
export function useSetPrivate(domain: Domain) {
  const refresh = useRefresh(domain.subscription_id)
  const queryClient = useQueryClient()
  const t = useMessages(domainsMessages)
  return useMutation({
    mutationFn: (tailnetOnly: boolean) => setDomainPrivate(domain, tailnetOnly),
    onSuccess: (changed) => {
      refresh()
      void queryClient.invalidateQueries({ queryKey: ["domain-dns"] })
      toast.success(
        changed.tailnet_only ? t.privacy.madePrivate : t.privacy.madePublic
      )
    },
  })
}

/** Certificate actions of one domain. Each answers the updated domain. */
export function useSslMutations(domain: Domain) {
  const refresh = useRefresh(domain.subscription_id)
  const t = useMessages(domainsMessages)
  const done = (message: string) => () => {
    refresh()
    toast.success(message)
  }

  return {
    issue: useMutation({
      mutationFn: (options?: IssueOptions) =>
        issueCertificate(domain.id, options),
      onSuccess: done(t.ssl.issued),
    }),
    /** No toast: the result is shown in the SSL peek. */
    probe: useMutation({
      mutationFn: () => probeCertificate(domain.id),
      onSettled: () => refresh(),
    }),
    selfSigned: useMutation({
      mutationFn: () => selfSignedCertificate(domain.id),
      onSuccess: done(t.ssl.selfSignedDone),
    }),
    wildcard: useMutation({
      mutationFn: (provider?: number) => issueWildcard(domain.id, provider),
      onSuccess: (result) => {
        refresh()
        toast.success(
          result.status === "issued"
            ? t.ssl.wildcardIssued
            : t.ssl.wildcardPending
        )
      },
    }),
    verify: useMutation({
      mutationFn: () => verifyWildcard(domain.id),
      onSuccess: done(t.ssl.wildcardIssued),
    }),
    upload: useMutation({
      mutationFn: (body: { private_key: string; certificate: string }) =>
        uploadCertificate(domain.id, body),
      onSuccess: done(t.ssl.uploaded),
    }),
    configure: useMutation({
      mutationFn: (options: SslOptions) => configureSsl(domain.id, options),
      onSuccess: done(t.ssl.saved),
    }),
    remove: useMutation({
      mutationFn: () => removeCertificate(domain),
      onSuccess: done(t.ssl.removed),
    }),
  }
}

export function usePublishPrivateDns(domain: Domain) {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: ({
      provider,
      confirm,
    }: {
      provider: number
      confirm?: string
    }) => publishPrivateDns(domain.id, provider, confirm),
    onSettled: () => {
      void queryClient.invalidateQueries({ queryKey: actionsQueryKey })
      void queryClient.invalidateQueries({ queryKey: dnsQueryKey(domain.id) })
    },
  })
}
