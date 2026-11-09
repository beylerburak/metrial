import { TriangleAlertIcon } from "lucide-react"
import { useState } from "react"

import { Callout } from "@/components/shared/callout"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { useMailMutations } from "../hooks/use-mail"
import { layoutMessages } from "../layout-messages"
import type { ClientLayout, Mailbox } from "../types"
import { FormDialog } from "./form-dialog"

const LAYOUTS: ClientLayout[] = ["metrial", "plesk"]

/** The client layout select (admins only; customers never see it). */
export function LayoutField({
  id,
  value,
  onChange,
}: {
  id: string
  value: ClientLayout
  onChange: (value: ClientLayout) => void
}) {
  const t = useMessages(layoutMessages)
  return (
    <Field>
      <FieldLabel htmlFor={id}>{t.label}</FieldLabel>
      <Select value={value} onValueChange={(v) => onChange(v as ClientLayout)}>
        <SelectTrigger id={id} className="w-full">
          <SelectValue />
        </SelectTrigger>
        <SelectContent>
          {LAYOUTS.map((l) => (
            <SelectItem key={l} value={l}>
              {t.options[l]}
            </SelectItem>
          ))}
        </SelectContent>
      </Select>
      <FieldDescription>{t.hint}</FieldDescription>
    </Field>
  )
}

/** Modal (admins): switch a mailbox between the metrial and the Plesk client layout. */
export function LayoutDialog({
  mailbox,
  open,
  onOpenChange,
}: {
  mailbox: Mailbox
  open: boolean
  onOpenChange: (open: boolean) => void
}) {
  const t = useMessages(layoutMessages)
  const { updateMailbox } = useMailMutations()
  const errorMessage = useErrorMessage()
  const [layout, setLayout] = useState<ClientLayout>(mailbox.client_layout)
  const changed = layout !== mailbox.client_layout

  return (
    <FormDialog
      open={open}
      onOpenChange={(next) => {
        onOpenChange(next)
        if (!next) updateMailbox.reset()
      }}
      title={t.title}
      description={mailbox.address}
      submitLabel={t.submit}
      invalid={!changed}
      isPending={updateMailbox.isPending}
      error={updateMailbox.isError ? errorMessage(updateMailbox.error) : null}
      onSubmit={() =>
        updateMailbox.mutate(
          { id: mailbox.id, changes: { client_layout: layout } },
          { onSuccess: () => onOpenChange(false) }
        )
      }
    >
      <LayoutField id="mb-layout" value={layout} onChange={setLayout} />
      {changed ? (
        <Callout
          icon={TriangleAlertIcon}
          variant="caution"
          lead={t.warningLead}
        >
          {t.warning}
        </Callout>
      ) : null}
    </FormDialog>
  )
}
