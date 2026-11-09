import type { ComponentProps } from "react"

import { FormDialog as SharedFormDialog } from "@/components/shared/form-dialog"

type FormDialogProps = Omit<
  ComponentProps<typeof SharedFormDialog>,
  "disabled"
> & {
  /** Disables the submit button. */
  invalid?: boolean
}

/** The shared form dialog with the mail dialogs' `invalid` prop. */
export function FormDialog({ invalid, ...props }: FormDialogProps) {
  return <SharedFormDialog {...props} disabled={invalid} />
}
