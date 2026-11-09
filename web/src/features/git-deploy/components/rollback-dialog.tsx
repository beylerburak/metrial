import { ConfirmDialog } from "@/components/shared/confirm-dialog"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { useRollback } from "../hooks/use-site-git-mutations"
import { gitDeployMessages } from "../messages"

type RollbackDialogProps = {
  /** The deployment whose release becomes live again; `null` keeps the dialog closed. */
  deploymentId: number | null
  onClose: () => void
}

export function RollbackDialog({ deploymentId, onClose }: RollbackDialogProps) {
  const { rollback: t } = useMessages(gitDeployMessages)
  const mutation = useRollback()
  const errorMessage = useErrorMessage()

  return (
    <ConfirmDialog
      open={deploymentId !== null}
      onOpenChange={(open) => {
        if (!open) {
          mutation.reset()
          onClose()
        }
      }}
      title={t.title}
      description={t.description(deploymentId ?? 0)}
      submitLabel={t.submit}
      isPending={mutation.isPending}
      error={mutation.isError ? errorMessage(mutation.error) : null}
      onConfirm={() => {
        if (deploymentId !== null) {
          mutation.mutate(deploymentId, { onSuccess: onClose })
        }
      }}
    />
  )
}
