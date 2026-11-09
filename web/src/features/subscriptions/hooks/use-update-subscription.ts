import { useMessages } from "@/i18n"
import { useRecordMutation } from "@/lib/use-record-mutation"

import { updateSubscription } from "../api"
import { subscriptionsMessages } from "../messages"
import type { SubscriptionChanges } from "../types"

/**
 * Changes plan, customer or term. Refreshes every query: the change can resume or expire the
 * subscription and shows up on customer pages, the activity log and notifications.
 */
export function useUpdateSubscription() {
  const t = useMessages(subscriptionsMessages)

  return useRecordMutation({
    mutationFn: ({ id, ...changes }: SubscriptionChanges & { id: number }) =>
      updateSubscription(id, changes),
    invalidate: [[]],
    successMessage: (subscription) => t.updated(subscription.domain),
  })
}
