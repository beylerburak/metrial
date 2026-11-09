import { useState } from "react"

import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { useMessages } from "@/i18n"

import { validName } from "../../lib/paths"
import { filesMessages } from "../../messages"
import { FormDialog } from "@/components/shared/form-dialog"

type NameDialogProps = {
  open: boolean
  onOpenChange: (open: boolean) => void
  title: string
  description?: string
  label: string
  submitLabel: string
  initialName: string
  isPending: boolean
  error?: string | null
  onSubmit: (name: string) => void
}

/** Asks for one file or folder name (new file, new folder, rename, archive, extract). */
export function NameDialog(props: NameDialogProps) {
  // Remount per opening so the field starts from `initialName`.
  return props.open ? (
    <NameDialogBody key={props.initialName} {...props} />
  ) : null
}

function NameDialogBody({
  open,
  onOpenChange,
  title,
  description,
  label,
  submitLabel,
  initialName,
  isPending,
  error,
  onSubmit,
}: NameDialogProps) {
  const t = useMessages(filesMessages)
  const [name, setName] = useState(initialName)
  const valid = validName(name)

  return (
    <FormDialog
      open={open}
      onOpenChange={onOpenChange}
      title={title}
      description={description}
      submitLabel={submitLabel}
      disabled={!valid}
      isPending={isPending}
      error={error}
      onSubmit={() => onSubmit(name.trim())}
    >
      <Field>
        <FieldLabel htmlFor="file-name">{label}</FieldLabel>
        <Input
          id="file-name"
          value={name}
          onChange={(event) => setName(event.target.value)}
          onFocus={(event) => {
            // Select the stem so typing keeps the extension.
            const dot = initialName.lastIndexOf(".")
            if (dot > 0) event.currentTarget.setSelectionRange(0, dot)
          }}
          autoComplete="off"
          spellCheck={false}
          aria-invalid={name.length > 0 && !valid}
          autoFocus
        />
        {name.length > 0 && !valid ? (
          <FieldDescription className="text-error">
            {t.dialogs.invalidName}
          </FieldDescription>
        ) : null}
      </Field>
    </FormDialog>
  )
}
