import { apiRequest } from "@/lib/api-client"

import { mailQueryKey } from "./api"
import type {
  DomainSpam,
  MailboxSpam,
  SpamOverrideChanges,
  SpamServer,
  SpamServerSettings,
  SubscriptionSpam,
} from "./spam-types"

export const spamQueryKey = [...mailQueryKey, "spam"] as const

export const spamServerQueryKey = [...spamQueryKey, "server"] as const

export const subscriptionSpamQueryKey = (subscriptionId: number) =>
  [...spamQueryKey, "subscription", subscriptionId] as const

/** Admin only. */
export function fetchSpamServer() {
  return apiRequest<SpamServer>("/mail/spam")
}

export function updateSpamServer(changes: Partial<SpamServerSettings>) {
  return apiRequest<SpamServer>("/mail/spam", {
    method: "PATCH",
    body: changes,
  })
}

export function fetchSubscriptionSpam(subscriptionId: number) {
  return apiRequest<SubscriptionSpam>(
    `/subscriptions/${subscriptionId}/mail/spam`
  )
}

export function updateDomainSpam(
  domainId: number,
  changes: SpamOverrideChanges
) {
  return apiRequest<DomainSpam>(`/domains/${domainId}/mail/spam`, {
    method: "PATCH",
    body: changes,
  })
}

export function updateMailboxSpam(
  mailboxId: number,
  changes: SpamOverrideChanges
) {
  return apiRequest<MailboxSpam>(`/mailboxes/${mailboxId}/spam`, {
    method: "PATCH",
    body: changes,
  })
}
