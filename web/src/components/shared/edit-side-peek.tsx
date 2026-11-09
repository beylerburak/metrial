import type { LucideIcon } from "lucide-react"
import type { ReactNode } from "react"

import { SidePeekForm } from "@/components/shared/side-peek"
import { commonMessages, useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

type EditMutation<TVariables> = {
  isPending: boolean
  isError: boolean
  error: unknown
  mutateAsync: (variables: TVariables) => Promise<unknown>
  reset: () => void
}

type EditSidePeekProps<TVariables> = {
  open: boolean
  onOpenChange: (open: boolean) => void
  mutation: EditMutation<TVariables>
  /** Maps the submitted form to the mutation payload. */
  toPayload: (form: FormData) => TVariables
  icon: LucideIcon
  title: string
  /** Shown when the API answers 409. */
  conflictMessage?: string
  /** Fields with the record's current values as defaults (same as the create form). */
  children: ReactNode
}

/** The create side peek's sibling for editing: opened by the caller, "Save changes" footer. */
export function EditSidePeek<TVariables>({
  open,
  onOpenChange,
  mutation,
  toPayload,
  icon,
  title,
  conflictMessage,
  children,
}: EditSidePeekProps<TVariables>) {
  const common = useMessages(commonMessages)
  const errorMessage = useErrorMessage()

  return (
    <SidePeekForm
      open={open}
      onOpenChange={onOpenChange}
      icon={icon}
      title={title}
      submitLabel={common.save}
      isPending={mutation.isPending}
      error={
        mutation.isError
          ? errorMessage(
              mutation.error,
              conflictMessage ? { 409: conflictMessage } : {}
            )
          : null
      }
      onSubmit={(form) => mutation.mutateAsync(toPayload(form))}
      onClose={mutation.reset}
    >
      {children}
    </SidePeekForm>
  )
}
