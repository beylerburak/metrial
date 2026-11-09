import { actionsQueryKey } from "@/features/activity"
import { customersQueryKey } from "@/features/customers"
import { useMessages } from "@/i18n"
import { useCreateMutation } from "@/lib/use-create-mutation"

import { createSubscription, subscriptionsQueryKey } from "../api"
import { subscriptionsMessages } from "../messages"

export function useCreateSubscription() {
  const t = useMessages(subscriptionsMessages)

  return useCreateMutation({
    mutationFn: createSubscription,
    queryKey: subscriptionsQueryKey,
    // The customer page lists the customer's subscriptions.
    alsoInvalidate: [actionsQueryKey, customersQueryKey],
    successMessage: (subscription) => t.created(subscription.domain),
  })
}
