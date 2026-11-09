import { useState } from "react"

import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { useMessages } from "@/i18n"

import { filesMessages } from "../../messages"
import { FormDialog } from "@/components/shared/form-dialog"

type MoveDialogProps = {
  open: boolean
  onOpenChange: (open: boolean) => void
  mode: "move" | "copy"
  count: number
  initialFolder: string
  isPending: boolean
  error?: string | null
  onSubmit: (folder: string, mode: "move" | "copy") => void
}

/** Asks for the destination folder of a move or copy. */
export function MoveDialog(props: MoveDialogProps) {
  return props.open ? <MoveDialogBody {...props} /> : null
}

function MoveDialogBody({
  open,
  onOpenChange,
  mode,
  count,
  initialFolder,
  isPending,
  error,
  onSubmit,
}: MoveDialogProps) {
  const t = useMessages(filesMessages).dialogs.move
  const [folder, setFolder] = useState(
    initialFolder ? `/${initialFolder}` : "/"
  )
  const valid =
    !folder.split("/").some((part) => part === "..") && !folder.includes("\\")

  return (
    <FormDialog
      open={open}
      onOpenChange={onOpenChange}
      title={mode === "move" ? t.title : t.copyTitle}
      description={t.description(count)}
      submitLabel={mode === "move" ? t.submit : t.copySubmit}
      disabled={!valid}
      isPending={isPending}
      error={error}
      onSubmit={() => onSubmit(folder, mode)}
    >
      <Field>
        <FieldLabel htmlFor="move-folder">{t.label}</FieldLabel>
        <Input
          id="move-folder"
          value={folder}
          onChange={(event) => setFolder(event.target.value)}

          autoComplete="off"
          spellCheck={false}
          aria-invalid={!valid}
          autoFocus
        />
        <FieldDescription>{t.hint}</FieldDescription>
      </Field>
    </FormDialog>
  )
}
