import {
  useMutation,
  useQuery,
  useQueryClient,
  type QueryKey,
} from "@tanstack/react-query"

import { actionsQueryKey } from "@/features/activity"

import {
  createCustomerLogin,
  customerLoginsQueryKey,
  deleteLogin,
  fetchCustomerLogins,
  resetLoginPassword,
  resetLoginTotp,
  setLoginDisabled,
} from "../api"

export function useCustomerLogins(customerId: number) {
  return useQuery({
    queryKey: customerLoginsQueryKey(customerId),
    queryFn: () => fetchCustomerLogins(customerId),
  })
}

/**
 * Wraps a login mutation so the list (`listKey`: a customer's logins, or the team) and the
 * action log refresh afterwards.
 */
export function useLoginMutation<TData, TVariables>(
  listKey: QueryKey,
  mutationFn: (variables: TVariables) => Promise<TData>
) {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn,
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: listKey })
      void queryClient.invalidateQueries({ queryKey: actionsQueryKey })
    },
  })
}

export function useCreateLogin(customerId: number) {
  return useLoginMutation(
    customerLoginsQueryKey(customerId),
    createCustomerLogin
  )
}

export function useSetLoginDisabled(listKey: QueryKey) {
  return useLoginMutation(listKey, setLoginDisabled)
}

export function useDeleteLogin(listKey: QueryKey) {
  return useLoginMutation(listKey, deleteLogin)
}

export function useResetLoginPassword(listKey: QueryKey) {
  return useLoginMutation(listKey, resetLoginPassword)
}

export function useResetLoginTotp(listKey: QueryKey) {
  return useLoginMutation(listKey, resetLoginTotp)
}
