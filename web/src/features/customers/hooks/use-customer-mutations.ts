import { useQuery } from "@tanstack/react-query"

import { useMessages } from "@/i18n"
import { useRecordMutation } from "@/lib/use-record-mutation"

import {
  customerQueryKey,
  deleteCustomer,
  fetchCustomer,
  updateCustomer,
} from "../api"
import { customersMessages } from "../messages"
import type { Customer } from "../types"

/** Every cached query: the customer's name shows on subscriptions and in the log too. */
const EVERYTHING = [[]]

export function useCustomer<TSubscription>(id: number) {
  return useQuery({
    queryKey: customerQueryKey(id),
    queryFn: () => fetchCustomer<TSubscription>(id),
  })
}

export function useUpdateCustomer() {
  const t = useMessages(customersMessages)

  return useRecordMutation({
    mutationFn: updateCustomer,
    invalidate: EVERYTHING,
    successMessage: (customer) => t.updated(customer.name),
  })
}

export function useDeleteCustomer(onDeleted?: () => void) {
  const t = useMessages(customersMessages)

  return useRecordMutation({
    mutationFn: (customer: Customer) => deleteCustomer(customer.id),
    invalidate: EVERYTHING,
    successMessage: (_, customer) => t.deleted(customer.name),
    onSuccess: onDeleted,
  })
}
