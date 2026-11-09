import { useMessages } from "@/i18n"
import { useCreateMutation } from "@/lib/use-create-mutation"

import { createCustomer, customersQueryKey } from "../api"
import { customersMessages } from "../messages"

export function useCreateCustomer() {
  const t = useMessages(customersMessages)

  return useCreateMutation({
    mutationFn: createCustomer,
    queryKey: customersQueryKey,
    successMessage: (customer) => t.created(customer.name),
  })
}
