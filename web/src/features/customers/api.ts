import { apiRequest } from "@/lib/api-client"

import type {
  Customer,
  CustomerDetail,
  CustomerLogin,
  LoginInvite,
  NewCustomer,
  NewLogin,
} from "./types"

export const customersQueryKey = ["customers"] as const

export const customerQueryKey = (id: number) =>
  [...customersQueryKey, id] as const

export function fetchCustomers(): Promise<Customer[]> {
  return apiRequest<Customer[]>("/customers")
}

export function fetchCustomer<T>(id: number): Promise<CustomerDetail<T>> {
  return apiRequest<CustomerDetail<T>>(`/customers/${id}`)
}

export function createCustomer(customer: NewCustomer): Promise<Customer> {
  return apiRequest<Customer>("/customers", { method: "POST", body: customer })
}

export function updateCustomer({
  id,
  ...customer
}: NewCustomer & { id: number }): Promise<Customer> {
  return apiRequest<Customer>(`/customers/${id}`, {
    method: "PUT",
    body: customer,
  })
}

/** `409` while the customer has subscriptions. */
export function deleteCustomer(id: number): Promise<void> {
  return apiRequest<void>(`/customers/${id}`, { method: "DELETE" })
}

export const customerLoginsQueryKey = (customerId: number) =>
  [...customerQueryKey(customerId), "logins"] as const

export function fetchCustomerLogins(
  customerId: number
): Promise<CustomerLogin[]> {
  return apiRequest<CustomerLogin[]>(`/customers/${customerId}/users`)
}

export function createCustomerLogin({
  customerId,
  ...login
}: NewLogin & { customerId: number }): Promise<{
  user: CustomerLogin
  invite: LoginInvite | null
}> {
  return apiRequest(`/customers/${customerId}/users`, {
    method: "POST",
    body: login,
  })
}

export function setLoginDisabled({
  id,
  disabled,
}: {
  id: number
  disabled: boolean
}): Promise<CustomerLogin> {
  return apiRequest<CustomerLogin>(
    `/users/${id}/${disabled ? "disable" : "enable"}`,
    { method: "POST" }
  )
}

export function deleteLogin(id: number): Promise<CustomerLogin> {
  return apiRequest<CustomerLogin>(`/users/${id}`, { method: "DELETE" })
}

/** Without `password` the answer carries a fresh reset link. */
export function resetLoginPassword({
  id,
  password,
}: {
  id: number
  password?: string
}): Promise<{ invite: LoginInvite | null }> {
  return apiRequest(`/users/${id}/password`, {
    method: "POST",
    body: password === undefined ? {} : { password },
  })
}

export function resetLoginTotp(id: number): Promise<CustomerLogin> {
  return apiRequest<CustomerLogin>(`/users/${id}/totp/reset`, {
    method: "POST",
  })
}
