import { apiRequest } from "@/lib/api-client"

import type {
  MailAlias,
  MailDnsCheck,
  MailDomain,
  MailOverview,
  Mailbox,
  MailboxChanges,
  MailboxCredentials,
  NewMailbox,
  ServerMail,
  WebmailLink,
  WebmailStatus,
} from "./types"

export const mailQueryKey = ["mail"] as const

export const mailOverviewQueryKey = (subscriptionId: number) =>
  [...mailQueryKey, "subscription", subscriptionId] as const

export const mailDnsQueryKey = (domainId: number) =>
  [...mailQueryKey, "dns", domainId] as const

export const webmailStatusQueryKey = [...mailQueryKey, "webmail"] as const

export function fetchMailOverview(subscriptionId: number) {
  return apiRequest<MailOverview>(`/subscriptions/${subscriptionId}/mail`)
}

export function fetchMailDns(domainId: number) {
  return apiRequest<MailDnsCheck>(`/domains/${domainId}/mail/dns`)
}

export function fetchWebmailStatus() {
  return apiRequest<WebmailStatus>("/mail/webmail")
}

export const serverMailQueryKey = [...mailQueryKey, "server"] as const

/** The server's own mail: where root/postmaster go, SPF and DKIM of the host name (live). */
export function fetchServerMail() {
  return apiRequest<ServerMail>("/mail/server")
}

export function setMailEnabled(domainId: number, enabled: boolean) {
  return apiRequest<MailDomain>(
    `/domains/${domainId}/mail/${enabled ? "enable" : "disable"}`,
    { method: "POST" }
  )
}

export function removeMail(domainId: number, confirm: string) {
  return apiRequest<MailDomain>(`/domains/${domainId}/mail`, {
    method: "DELETE",
    body: { confirm },
  })
}

export function setCatchAll(domainId: number, targets: string[]) {
  return apiRequest<MailDomain>(`/domains/${domainId}/mail/catch-all`, {
    method: "PUT",
    body: { targets },
  })
}

export function rotateDkim(domainId: number) {
  return apiRequest<MailDomain>(`/domains/${domainId}/mail/dkim`, {
    method: "POST",
  })
}

export function createMailbox(domainId: number, input: NewMailbox) {
  return apiRequest<MailboxCredentials>(`/domains/${domainId}/mailboxes`, {
    method: "POST",
    body: input,
  })
}

export function updateMailbox(id: number, changes: MailboxChanges) {
  return apiRequest<Mailbox>(`/mailboxes/${id}`, {
    method: "PATCH",
    body: changes,
  })
}

export function setMailboxPassword(id: number, password?: string) {
  return apiRequest<MailboxCredentials>(`/mailboxes/${id}/password`, {
    method: "POST",
    body: password ? { password } : {},
  })
}

/** A single-use link (60 s) that opens Roundcube already logged in as the mailbox. */
export function openMailboxWebmail(id: number) {
  return apiRequest<WebmailLink>(`/mailboxes/${id}/webmail`, { method: "POST" })
}

export function removeMailbox(id: number, confirm: string) {
  return apiRequest<Mailbox>(`/mailboxes/${id}`, {
    method: "DELETE",
    body: { confirm },
  })
}

export function createAlias(
  domainId: number,
  localPart: string,
  targets: string[]
) {
  return apiRequest<MailAlias>(`/domains/${domainId}/mail-aliases`, {
    method: "POST",
    body: { local_part: localPart, targets },
  })
}

export function updateAlias(id: number, targets: string[]) {
  return apiRequest<MailAlias>(`/mail-aliases/${id}`, {
    method: "PUT",
    body: { targets },
  })
}

export function removeAlias(id: number) {
  return apiRequest<MailAlias>(`/mail-aliases/${id}`, { method: "DELETE" })
}
