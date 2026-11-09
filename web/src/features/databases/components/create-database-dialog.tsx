import { useState } from "react"

import { FormDialog } from "@/components/shared/form-dialog"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import {
  InputGroup,
  InputGroupAddon,
  InputGroupInput,
  InputGroupText,
} from "@/components/ui/input-group"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { useCreateDatabase } from "../hooks/use-database-mutations"
import { databasesMessages } from "../messages"
import type { DatabaseCredentials, DatabaseEngine } from "../types"

type CreateDatabaseDialogProps = {
  subscriptionId: number
  /** Names get `<sysUser>_` in front. */
  sysUser: string
  engines: DatabaseEngine[]
  open: boolean
  onOpenChange: (open: boolean) => void
  onCreated: (credentials: DatabaseCredentials) => void
}

/** Modal: engine and name suffix; the generated password is shown afterwards. */
export function CreateDatabaseDialog({
  subscriptionId,
  sysUser,
  engines,
  open,
  onOpenChange,
  onCreated,
}: CreateDatabaseDialogProps) {
  const t = useMessages(databasesMessages)
  const d = t.createDialog
  const mutation = useCreateDatabase(subscriptionId)
  const errorMessage = useErrorMessage()
  const [engine, setEngine] = useState<DatabaseEngine>(engines[0] ?? "mysql")
  const [name, setName] = useState("")

  function handleOpenChange(next: boolean) {
    if (mutation.isPending) {
      return
    }
    onOpenChange(next)
    if (!next) {
      mutation.reset()
      setName("")
    }
  }

  function submit() {
    mutation.mutate(
      { engine, name: name.trim() },
      {
        onSuccess: (created) => {
          handleOpenChange(false)
          onCreated(created)
        },
      }
    )
  }

  return (
    <FormDialog
      open={open}
      onOpenChange={handleOpenChange}
      title={d.title}
      description={d.description}
      submitLabel={d.submit}
      disabled={!name}
      isPending={mutation.isPending}
      error={
        mutation.isError
          ? errorMessage(mutation.error, { 400: d.invalid, 409: d.conflict })
          : null
      }
      onSubmit={submit}
    >
      <Field>
        <FieldLabel htmlFor="db-engine">{d.engine}</FieldLabel>
        <Select
          value={engine}
          onValueChange={(v) => setEngine(v as DatabaseEngine)}
        >
          <SelectTrigger id="db-engine">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {engines.map((e) => (
              <SelectItem key={e} value={e}>
                {t.engines[e]}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      </Field>
      <Field>
        <FieldLabel htmlFor="db-name">{d.name}</FieldLabel>
        <InputGroup>
          <InputGroupAddon>
            <InputGroupText>{sysUser}_</InputGroupText>
          </InputGroupAddon>
          <InputGroupInput
            id="db-name"
            value={name}
            onChange={(e) => setName(e.target.value.toLowerCase())}

            pattern="[a-z0-9][a-z0-9_]*"
            maxLength={Math.max(1, Math.min(24, 31 - sysUser.length))}
            placeholder="shop"
            autoComplete="off"
            autoCapitalize="off"
            spellCheck={false}
            required
            autoFocus
          />
        </InputGroup>
        <FieldDescription>{d.nameHint}</FieldDescription>
      </Field>
    </FormDialog>
  )
}
