import { Page } from "@/components/shared/page"
import { useMessages } from "@/i18n"

import { CreateCustomerDialog } from "../components/create-customer-dialog"
import { CustomersTable } from "../components/customers-table"
import { useCustomers } from "../hooks/use-customers"
import { customersMessages } from "../messages"

export function CustomersPage() {
  const query = useCustomers()
  const t = useMessages(customersMessages)

  return (
    <Page
      title={t.title}
      description={t.pageDescription}
      actions={<CreateCustomerDialog />}
    >
      <CustomersTable query={query} />
    </Page>
  )
}
