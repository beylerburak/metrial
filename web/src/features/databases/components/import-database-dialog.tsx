import { useState } from "react"

import { FormDialog } from "@/components/shared/form-dialog"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { useImportDatabase } from "../hooks/use-database-mutations"
import { databasesMessages } from "../messages"
import type { Database } from "../types"

type ImportDatabaseDialogProps = {
  database: Database
  open: boolean
  onOpenChange: (open: boolean) => void
}

/** Uploads an SQL file and runs it as the database user. */
export function ImportDatabaseDialog({
  database,
  open,
  onOpenChange,
}: ImportDatabaseDialogProps) {
  const t = useMessages(databasesMessages).importDialog
  const mutation = useImportDatabase(database.id)
  const errorMessage = useErrorMessage()
  const [file, setFile] = useState<File | null>(null)
  const [password, setPassword] = useState("")

  function handleOpenChange(next: boolean) {
    if (mutation.isPending) {
      return
    }
    onOpenChange(next)
    if (!next) {
      mutation.reset()
      setFile(null)
      setPassword("")
    }
  }

  function submit() {
    if (!file) {
      return
    }
    mutation.mutate(
      { file, password },
      { onSuccess: () => handleOpenChange(false) }
    )
  }

  return (
    <FormDialog
      open={open}
      onOpenChange={handleOpenChange}
      title={t.title}
      description={t.description(database.name)}
      submitLabel={t.submit}
      disabled={!file || !password}
      isPending={mutation.isPending}
      // Import errors carry the client's message (e.g. a SQL syntax error).
      error={
        mutation.isError
          ? mutation.error.message || errorMessage(mutation.error)
          : null
      }
      onSubmit={submit}
    >
      <Field>
        <FieldLabel htmlFor="db-import-file">{t.file}</FieldLabel>
        <Input
          id="db-import-file"
          type="file"
          accept=".sql,application/sql,text/plain"
          onChange={(e) => setFile(e.target.files?.[0] ?? null)}
          required
        />
      </Field>
      <Field>
        <FieldLabel htmlFor="db-import-password">{t.password}</FieldLabel>
        <Input
          id="db-import-password"
          type="password"
          value={password}
          onChange={(e) => setPassword(e.target.value)}
          autoComplete="off"
          required
        />
        <FieldDescription>{t.passwordHint}</FieldDescription>
      </Field>
    </FormDialog>
  )
}
