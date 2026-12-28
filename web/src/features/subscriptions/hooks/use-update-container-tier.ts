import { useMessages } from "@/i18n"
import { useRecordMutation } from "@/lib/use-record-mutation"
import { projectName } from "@/lib/project-name"

import { updateSubscriptionContainerTier } from "../api"
import { subscriptionsMessages } from "../messages"
import type { ContainerTierChoice } from "../types"

/** Sets a subscription's container tier; stacks and apps show the new ceiling too. */
export function useUpdateContainerTier() {
  const { containerTier: t } = useMessages(subscriptionsMessages)

  return useRecordMutation({
    mutationFn: ({
      id,
      tier,
      confirm,
    }: {
      id: number
      tier: ContainerTierChoice
      confirm: boolean
    }) => updateSubscriptionContainerTier(id, tier, confirm),
    invalidate: [[]],
    successMessage: (subscription) => t.saved(projectName(subscription)),
  })
}
