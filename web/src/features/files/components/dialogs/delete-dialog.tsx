import { useMessages } from "@/i18n"

import { filesMessages } from "../../messages"
import { FormDialog } from "@/components/shared/form-dialog"

type DeleteDialogProps = {
  open: boolean
  onOpenChange: (open: boolean) => void
  names: string[]
  isPending: boolean
  error?: string | null
  onConfirm: () => void
}

const SHOWN = 8

/** Confirms a (recursive) delete and lists what goes away. */
export function DeleteDialog({
  open,
  onOpenChange,
  names,
  isPending,
  error,
  onConfirm,
}: DeleteDialogProps) {
  const t = useMessages(filesMessages).dialogs.delete

  return (
    <FormDialog
      open={open}
      onOpenChange={onOpenChange}
      title={t.title(names.length)}
      description={t.description}
      submitLabel={t.submit}
      destructive
      isPending={isPending}
      error={error}
      onSubmit={onConfirm}
    >
      <ul className="flex max-h-48 list-disc flex-col gap-1 overflow-y-auto rounded-card-inner border border-gray-alpha-150 bg-gray-alpha-50 py-3 pr-4 pl-8 text-sm tabular-nums">
        {names.slice(0, SHOWN).map((name) => (
          <li key={name} className="truncate">
            {name}
          </li>
        ))}
        {names.length > SHOWN ? (
          <li className="list-none text-muted-foreground">
            +{names.length - SHOWN}
          </li>
        ) : null}
      </ul>
    </FormDialog>
  )
}
