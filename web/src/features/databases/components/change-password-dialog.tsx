import { FormDialog } from "@/components/shared/form-dialog"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { useChangeDatabasePassword } from "../hooks/use-database-mutations"
import { databasesMessages } from "../messages"
import type { Database, DatabaseCredentials } from "../types"

type ChangePasswordDialogProps = {
  database: Database
  open: boolean
  onOpenChange: (open: boolean) => void
  onChanged: (credentials: DatabaseCredentials) => void
}

/** Confirms the password reset; the new password is shown by the caller. */
export function ChangePasswordDialog({
  database,
  open,
  onOpenChange,
  onChanged,
}: ChangePasswordDialogProps) {
  const t = useMessages(databasesMessages).passwordDialog
  const mutation = useChangeDatabasePassword(database.id)
  const errorMessage = useErrorMessage()

  function handleOpenChange(next: boolean) {
    if (mutation.isPending) {
      return
    }
    onOpenChange(next)
    if (!next) {
      mutation.reset()
    }
  }

  return (
    <FormDialog
      open={open}
      onOpenChange={handleOpenChange}
      title={t.title}
      description={t.description(database.name)}
      submitLabel={t.submit}
      isPending={mutation.isPending}
      error={mutation.isError ? errorMessage(mutation.error) : null}
      onSubmit={() =>
        mutation.mutate(undefined, {
          onSuccess: (credentials) => {
            handleOpenChange(false)
            onChanged(credentials)
          },
        })
      }
    />
  )
}
