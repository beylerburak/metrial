import { useMutation, useQueryClient } from "@tanstack/react-query"
import { toast } from "sonner"

import { actionsQueryKey } from "@/features/activity"
import { useMessages } from "@/i18n"
import { projectName } from "@/lib/project-name"

import { changeSubscriptionStatus, subscriptionsQueryKey } from "../api"
import { subscriptionsMessages } from "../messages"
import type { SubscriptionStatusAction } from "../types"

/** Suspend or resume any subscription; refreshes the list and the detail queries. */
export function useSubscriptionStatus() {
  const queryClient = useQueryClient()
  const { detail } = useMessages(subscriptionsMessages)

  return useMutation({
    mutationFn: ({
      id,
      action,
    }: {
      id: number
      action: SubscriptionStatusAction
    }) => changeSubscriptionStatus(id, action),
    onSuccess: (subscription, { action }) => {
      // The list key is a prefix of the detail key, so this refreshes both.
      void queryClient.invalidateQueries({ queryKey: subscriptionsQueryKey })
      void queryClient.invalidateQueries({ queryKey: actionsQueryKey })
      toast.success(
        action === "suspend"
          ? detail.suspended(projectName(subscription))
          : detail.resumed(projectName(subscription))
      )
    },
  })
}
