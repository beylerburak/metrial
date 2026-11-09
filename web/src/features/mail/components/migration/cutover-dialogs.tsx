import { ConfirmDeleteDialog } from "@/components/shared/confirm-delete-dialog"
import { ConfirmDialog } from "@/components/shared/confirm-dialog"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { useRemoteDomainMutations } from "../../hooks/use-migration"
import { migrationMessages } from "../../migration-messages"

type Target = { id: number; name: string }
type DialogProps = { target: Target | null; onClose: () => void }

/** Starts the background copy; the domain's progress is polled by its lists. */
export function CutoverDialog({ target, onClose }: DialogProps) {
  const t = useMessages(migrationMessages).remote.cutoverDialog
  const { cutover } = useRemoteDomainMutations()
  const errorMessage = useErrorMessage()
  return (
    <ConfirmDialog
      open={target !== null}
      onOpenChange={(next) => {
        if (!next) {
          onClose()
          cutover.reset()
        }
      }}
      title={t.title(target?.name ?? "")}
      description={t.description}
      submitLabel={t.submit}
      isPending={cutover.isPending}
      error={cutover.isError ? errorMessage(cutover.error) : null}
      onConfirm={() =>
        target && cutover.mutate(target.id, { onSuccess: onClose })
      }
    />
  )
}

/** Local to remote: the admin types the domain; mail delivered here since the cutover stays here. */
export function RollbackDialog({ target, onClose }: DialogProps) {
  const t = useMessages(migrationMessages).remote.rollbackDialog
  const { rollback } = useRemoteDomainMutations()
  const errorMessage = useErrorMessage()
  const name = target?.name ?? ""
  return (
    <ConfirmDeleteDialog
      key={name}
      open={target !== null}
      onOpenChange={(next) => {
        if (!next) {
          onClose()
          rollback.reset()
        }
      }}
      title={t.title(name)}
      description={t.description}
      consequences={t.consequences}
      confirmValue={name}
      confirmLabel={t.confirm(name)}
      submitLabel={t.submit}
      isPending={rollback.isPending}
      error={rollback.isError ? errorMessage(rollback.error) : null}
      onConfirm={() =>
        target &&
        rollback.mutate(
          { id: target.id, name: target.name },
          { onSuccess: onClose }
        )
      }
    />
  )
}
