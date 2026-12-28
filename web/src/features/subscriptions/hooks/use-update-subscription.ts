import { useMessages, useRecordTerm } from "@/i18n"
import { useRecordMutation } from "@/lib/use-record-mutation"
import { projectName } from "@/lib/project-name"

import { updateSubscription } from "../api"
import { subscriptionsMessages } from "../messages"
import type { SubscriptionChanges } from "../types"
import { termOfRecord } from "./use-record-path"

/**
 * Changes plan, customer or term. Refreshes every query: the change can resume or expire the
 * subscription and shows up on customer pages, the activity log and notifications.
 */
export function useUpdateSubscription() {
  const t = useMessages(subscriptionsMessages)
  const open = useRecordTerm()

  return useRecordMutation({
    mutationFn: ({ id, ...changes }: SubscriptionChanges & { id: number }) =>
      updateSubscription(id, changes),
    invalidate: [[]],
    // A new owner can turn a project into a subscription or back: it moves to the other view.
    successMessage: (s) =>
      termOfRecord(s) === open
        ? t.updated(projectName(s))
        : s.customer_id === null
          ? t.moved.toProject(projectName(s))
          : t.moved.toSubscription(projectName(s), s.customer_name ?? ""),
  })
}
