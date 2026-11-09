import { useQuery } from "@tanstack/react-query"

import { customersQueryKey, fetchCustomers } from "../api"

export function useCustomers({ enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    queryKey: customersQueryKey,
    queryFn: fetchCustomers,
    enabled,
  })
}
