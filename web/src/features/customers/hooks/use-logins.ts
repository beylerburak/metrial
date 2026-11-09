import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"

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

/** Wraps a login mutation so the list and the action log refresh afterwards. */
function useLoginMutation<TData, TVariables>(
  customerId: number,
  mutationFn: (variables: TVariables) => Promise<TData>
) {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn,
    onSuccess: () => {
      void queryClient.invalidateQueries({
        queryKey: customerLoginsQueryKey(customerId),
      })
      void queryClient.invalidateQueries({ queryKey: actionsQueryKey })
    },
  })
}

export function useCreateLogin(customerId: number) {
  return useLoginMutation(customerId, createCustomerLogin)
}

export function useSetLoginDisabled(customerId: number) {
  return useLoginMutation(customerId, setLoginDisabled)
}

export function useDeleteLogin(customerId: number) {
  return useLoginMutation(customerId, deleteLogin)
}

export function useResetLoginPassword(customerId: number) {
  return useLoginMutation(customerId, resetLoginPassword)
}

export function useResetLoginTotp(customerId: number) {
  return useLoginMutation(customerId, resetLoginTotp)
}
