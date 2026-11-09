import { UserRoundIcon } from "lucide-react"

import { CreateSidePeek } from "@/components/shared/create-side-peek"
import { useMessages } from "@/i18n"

import { useCreateCustomer } from "../hooks/use-create-customer"
import { customersMessages } from "../messages"
import { toNewCustomer } from "../lib/new-customer"
import { CustomerFormFields } from "./customer-form-fields"

export function CreateCustomerDialog() {
  const mutation = useCreateCustomer()
  const t = useMessages(customersMessages)
  const f = t.form

  return (
    <CreateSidePeek
      mutation={mutation}
      toPayload={toNewCustomer}
      icon={UserRoundIcon}
      triggerLabel={t.add}
      title={f.title}
      submitLabel={f.submit}
      duplicateMessage={f.duplicate}
    >
      <CustomerFormFields />
    </CreateSidePeek>
  )
}
