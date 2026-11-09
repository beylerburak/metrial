import { UserRoundIcon } from "lucide-react"

import { ConfirmDialog } from "@/components/shared/confirm-dialog"
import { EditSidePeek } from "@/components/shared/edit-side-peek"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import {
  useDeleteCustomer,
  useUpdateCustomer,
} from "../hooks/use-customer-mutations"
import { toNewCustomer } from "../lib/new-customer"
import { customersMessages } from "../messages"
import type { Customer } from "../types"
import { CustomerFormFields } from "./customer-form-fields"

/** Edit side peek for `customer`; closed while it is null. */
export function EditCustomerPeek({
  customer,
  onClose,
}: {
  customer: Customer | null
  onClose: () => void
}) {
  const t = useMessages(customersMessages)
  const mutation = useUpdateCustomer()

  return (
    <EditSidePeek
      key={customer?.id}
      open={customer !== null}
      onOpenChange={(open) => !open && onClose()}
      mutation={mutation}
      toPayload={(form) => ({ ...toNewCustomer(form), id: customer?.id ?? 0 })}
      icon={UserRoundIcon}
      title={t.edit.title}
      conflictMessage={t.form.duplicate}
    >
      {customer ? <CustomerFormFields customer={customer} /> : null}
    </EditSidePeek>
  )
}

/** Delete confirmation for `customer`; 409 explains that subscriptions block it. */
export function DeleteCustomerDialog({
  customer,
  onClose,
  onDeleted,
}: {
  customer: Customer | null
  onClose: () => void
  onDeleted?: () => void
}) {
  const t = useMessages(customersMessages)
  const errorMessage = useErrorMessage()
  const mutation = useDeleteCustomer(onDeleted)

  return (
    <ConfirmDialog
      open={customer !== null}
      onOpenChange={(open) => {
        if (!open) {
          onClose()
          mutation.reset()
        }
      }}
      title={t.deleteDialog.title}
      description={t.deleteDialog.description(customer?.name ?? "")}
      submitLabel={t.deleteDialog.submit}
      destructive
      isPending={mutation.isPending}
      error={
        mutation.isError
          ? errorMessage(mutation.error, { 409: t.deleteDialog.inUse })
          : null
      }
      onConfirm={() =>
        customer && mutation.mutate(customer, { onSuccess: onClose })
      }
    />
  )
}
