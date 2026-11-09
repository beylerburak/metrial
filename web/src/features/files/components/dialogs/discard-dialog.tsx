import { useMessages } from "@/i18n"

import { filesMessages } from "../../messages"
import { FormDialog } from "@/components/shared/form-dialog"

/** "Discard unsaved changes?" before leaving the editor. */
export function DiscardDialog({
  open,
  onStay,
  onDiscard,
}: {
  open: boolean
  onStay: () => void
  onDiscard: () => void
}) {
  const t = useMessages(filesMessages).editor

  return (
    <FormDialog
      open={open}
      onOpenChange={(next) => !next && onStay()}
      title={t.leaveTitle}
      description={t.leaveDescription}
      submitLabel={t.leaveConfirm}
      destructive
      isPending={false}
      onSubmit={onDiscard}
    />
  )
}
