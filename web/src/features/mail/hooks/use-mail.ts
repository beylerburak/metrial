import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"
import { toast } from "sonner"

import { actionsQueryKey } from "@/features/activity"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import {
  createAlias,
  createMailbox,
  fetchMailDns,
  fetchMailOverview,
  fetchServerMail,
  fetchWebmailStatus,
  mailDnsQueryKey,
  mailOverviewQueryKey,
  mailQueryKey,
  removeAlias,
  removeMail,
  removeMailbox,
  rotateDkim,
  setCatchAll,
  setMailboxPassword,
  setMailEnabled,
  updateAlias,
  updateMailbox,
  serverMailQueryKey,
  webmailStatusQueryKey,
} from "../api"
import { mailMessages } from "../messages"
import type { MailboxChanges, NewMailbox } from "../types"

export function useMailOverview(subscriptionId: number) {
  return useQuery({
    queryKey: mailOverviewQueryKey(subscriptionId),
    queryFn: () => fetchMailOverview(subscriptionId),
  })
}

/** Roundcube status of the server; admin only, so call it from admin pages. */
export function useWebmailStatus() {
  return useQuery({
    queryKey: webmailStatusQueryKey,
    queryFn: fetchWebmailStatus,
  })
}

/** The server's own mail (system aliases, host SPF/DKIM checked live); admin only. */
export function useServerMail() {
  return useQuery({
    queryKey: serverMailQueryKey,
    queryFn: fetchServerMail,
    staleTime: 60_000,
  })
}

/** Live DNS check; cached for a minute. */
export function useMailDns(domainId: number, enabled = true) {
  return useQuery({
    queryKey: mailDnsQueryKey(domainId),
    queryFn: () => fetchMailDns(domainId),
    staleTime: 60_000,
    enabled,
  })
}

/** Refreshes every mail query and the activity log. */
function useRefresh() {
  const queryClient = useQueryClient()
  return () => {
    for (const queryKey of [mailQueryKey, actionsQueryKey]) {
      void queryClient.invalidateQueries({ queryKey })
    }
  }
}

export function useMailMutations() {
  const refresh = useRefresh()
  const t = useMessages(mailMessages)
  const errorMessage = useErrorMessage()
  const done = (message: string) => () => {
    refresh()
    toast.success(message)
  }

  return {
    toggle: useMutation({
      mutationFn: ({
        domainId,
        enabled,
      }: {
        domainId: number
        enabled: boolean
      }) => setMailEnabled(domainId, enabled),
      onSuccess: (d) => {
        refresh()
        toast.success(
          d.mail?.enabled ? t.toasts.enabled(d.name) : t.toasts.disabled(d.name)
        )
      },
      // Turning mail on is a plain button without a dialog of its own.
      onError: (e, v) => {
        if (v.enabled) toast.error(errorMessage(e))
      },
    }),
    removeMail: useMutation({
      mutationFn: ({ domainId, name }: { domainId: number; name: string }) =>
        removeMail(domainId, name),
      onSuccess: (d) => {
        refresh()
        toast.success(t.toasts.removed(d.name))
      },
    }),
    catchAll: useMutation({
      mutationFn: ({
        domainId,
        targets,
      }: {
        domainId: number
        targets: string[]
      }) => setCatchAll(domainId, targets),
      onSuccess: done(t.toasts.saved),
    }),
    dkim: useMutation({
      mutationFn: (domainId: number) => rotateDkim(domainId),
      onSuccess: done(t.toasts.dkim),
    }),
    createMailbox: useMutation({
      mutationFn: ({
        domainId,
        input,
      }: {
        domainId: number
        input: NewMailbox
      }) => createMailbox(domainId, input),
      onSuccess: (m) => {
        refresh()
        toast.success(t.toasts.mailboxCreated(m.address))
      },
    }),
    updateMailbox: useMutation({
      mutationFn: ({ id, changes }: { id: number; changes: MailboxChanges }) =>
        updateMailbox(id, changes),
      onSuccess: done(t.toasts.saved),
    }),
    password: useMutation({
      mutationFn: ({ id, password }: { id: number; password?: string }) =>
        setMailboxPassword(id, password),
      onSuccess: done(t.toasts.password),
    }),
    removeMailbox: useMutation({
      mutationFn: ({ id, address }: { id: number; address: string }) =>
        removeMailbox(id, address),
      onSuccess: (m) => {
        refresh()
        toast.success(t.toasts.mailboxRemoved(m.address))
      },
    }),
    createAlias: useMutation({
      mutationFn: ({
        domainId,
        localPart,
        targets,
      }: {
        domainId: number
        localPart: string
        targets: string[]
      }) => createAlias(domainId, localPart, targets),
      onSuccess: (a) => {
        refresh()
        toast.success(t.toasts.aliasCreated(a.address))
      },
    }),
    updateAlias: useMutation({
      mutationFn: ({ id, targets }: { id: number; targets: string[] }) =>
        updateAlias(id, targets),
      onSuccess: done(t.toasts.saved),
    }),
    removeAlias: useMutation({
      mutationFn: (id: number) => removeAlias(id),
      onSuccess: (a) => {
        refresh()
        toast.success(t.toasts.aliasRemoved(a.address))
      },
    }),
  }
}
