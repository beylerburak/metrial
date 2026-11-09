import { ConfirmDeleteDialog } from "@/components/shared/confirm-delete-dialog"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { useDeleteSubscription } from "../hooks/use-delete-subscription"
import { subscriptionsMessages } from "../messages"
import type { Subscription } from "../types"

type DeleteSubscriptionDialogProps = {
  subscription: Pick<Subscription, "id" | "domain">
  open: boolean
  onOpenChange: (open: boolean) => void
}

export function DeleteSubscriptionDialog({
  subscription,
  open,
  onOpenChange,
}: DeleteSubscriptionDialogProps) {
  const { deleteDialog } = useMessages(subscriptionsMessages).detail
  const mutation = useDeleteSubscription(subscription.id, subscription.domain)
  const errorMessage = useErrorMessage()

  return (
    <ConfirmDeleteDialog
      open={open}
      onOpenChange={(next) => {
        onOpenChange(next)
        if (!next) {
          mutation.reset()
        }
      }}
      title={deleteDialog.title}
      description={deleteDialog.description(subscription.domain)}
      consequences={deleteDialog.consequences}
      confirmValue={subscription.domain}
      confirmLabel={deleteDialog.confirm(subscription.domain)}
      submitLabel={deleteDialog.submit}
      isPending={mutation.isPending}
      error={mutation.isError ? errorMessage(mutation.error) : null}
      onConfirm={() => mutation.mutate(subscription.domain)}
    />
  )
}
