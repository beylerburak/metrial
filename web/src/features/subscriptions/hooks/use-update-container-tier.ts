import { useMessages } from "@/i18n"
import { useRecordMutation } from "@/lib/use-record-mutation"

import { updateSubscriptionContainerTier } from "../api"
import { subscriptionsMessages } from "../messages"
import type { ContainerTierChoice } from "../types"

/** Sets a subscription's container tier; stacks and apps show the new ceiling too. */
export function useUpdateContainerTier() {
  const { containerTier: t } = useMessages(subscriptionsMessages)

  return useRecordMutation({
    mutationFn: ({ id, tier }: { id: number; tier: ContainerTierChoice }) =>
      updateSubscriptionContainerTier(id, tier),
    invalidate: [[]],
    successMessage: (subscription) => t.saved(subscription.domain),
  })
}
