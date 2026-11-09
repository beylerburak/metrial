import { ConfirmDeleteDialog } from "@/components/shared/confirm-delete-dialog"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { useDeleteDatabase } from "../hooks/use-database-mutations"
import { databasesMessages } from "../messages"
import type { Database } from "../types"

type DeleteDatabaseDialogProps = {
  database: Database
  open: boolean
  onOpenChange: (open: boolean) => void
}

export function DeleteDatabaseDialog({
  database,
  open,
  onOpenChange,
}: DeleteDatabaseDialogProps) {
  const t = useMessages(databasesMessages).deleteDialog
  const mutation = useDeleteDatabase(database.id, database.name)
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
      title={t.title}
      description={t.description(database.name)}
      consequences={t.consequences}
      confirmValue={database.name}
      confirmLabel={t.confirm(database.name)}
      submitLabel={t.submit}
      isPending={mutation.isPending}
      error={mutation.isError ? errorMessage(mutation.error) : null}
      onConfirm={() =>
        mutation.mutate(database.name, {
          onSuccess: () => onOpenChange(false),
        })
      }
    />
  )
}
