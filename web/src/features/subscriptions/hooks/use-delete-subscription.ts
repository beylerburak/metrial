import { useMutation, useQueryClient } from "@tanstack/react-query"
import { useNavigate } from "react-router"
import { toast } from "sonner"

import { actionsQueryKey } from "@/features/activity"
import { useRecordListPath } from "@/features/panel-view"
import { useLocalizedPath, useMessages } from "@/i18n"

import {
  deleteSubscription,
  subscriptionQueryKey,
  subscriptionsQueryKey,
} from "../api"
import { subscriptionsMessages } from "../messages"

/** Deletes a subscription by typing its domain, then returns to the list. */
export function useDeleteSubscription(id: number, domain: string) {
  const queryClient = useQueryClient()
  const navigate = useNavigate()
  const localize = useLocalizedPath()
  const listPath = useRecordListPath()
  const { detail } = useMessages(subscriptionsMessages)

  return useMutation({
    mutationFn: (confirm: string) => deleteSubscription(id, confirm),
    onSuccess: () => {
      queryClient.removeQueries({ queryKey: subscriptionQueryKey(id) })
      void queryClient.invalidateQueries({
        queryKey: subscriptionsQueryKey,
        exact: true,
      })
      void queryClient.invalidateQueries({ queryKey: actionsQueryKey })
      toast.success(detail.deleted(domain))
      void navigate(localize(listPath))
    },
  })
}
