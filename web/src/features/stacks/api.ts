import { apiRequest } from "@/lib/api-client"

import type {
  NewRoute,
  NewStack,
  Stack,
  StackChange,
  StackCheck,
  StackCheckRequest,
  StackLogs,
  StackVerb,
} from "./types"

export const stacksQueryKey = (subscriptionId: number) =>
  ["stacks", subscriptionId] as const

export const stackLogsQueryKey = (
  stackId: number,
  service: string,
  lines: number
) => ["stack-logs", stackId, service, lines] as const

export function fetchStacks(subscriptionId: number): Promise<Stack[]> {
  return apiRequest<Stack[]>(`/subscriptions/${subscriptionId}/stacks`)
}

export function createStack(
  subscriptionId: number,
  stack: NewStack
): Promise<Stack> {
  return apiRequest<Stack>(`/subscriptions/${subscriptionId}/stacks`, {
    method: "POST",
    body: stack,
  })
}

export function checkStack(
  subscriptionId: number,
  request: StackCheckRequest
): Promise<StackCheck> {
  return apiRequest<StackCheck>(
    `/subscriptions/${subscriptionId}/stacks/check`,
    {
      method: "POST",
      body: request,
    }
  )
}

export function updateStack(id: number, change: StackChange): Promise<Stack> {
  return apiRequest<Stack>(`/stacks/${id}`, { method: "PUT", body: change })
}

export function removeStack(id: number, confirm: string): Promise<unknown> {
  return apiRequest(`/stacks/${id}`, { method: "DELETE", body: { confirm } })
}

export function controlStack(id: number, verb: StackVerb): Promise<Stack> {
  return apiRequest<Stack>(`/stacks/${id}/${verb}`, { method: "POST" })
}

export function exposeStack(id: number, route: NewRoute): Promise<Stack> {
  return apiRequest<Stack>(`/stacks/${id}/routes`, {
    method: "POST",
    body: route,
  })
}

export function unexposeStack(
  id: number,
  domainId: number,
  path?: string
): Promise<Stack> {
  const query = path ? `?${new URLSearchParams({ path })}` : ""
  return apiRequest<Stack>(`/stacks/${id}/routes/${domainId}${query}`, {
    method: "DELETE",
  })
}

export function fetchStackLogs(
  id: number,
  service: string,
  lines: number
): Promise<StackLogs> {
  const query = new URLSearchParams({ lines: String(lines) })
  if (service) query.set("service", service)
  return apiRequest<StackLogs>(`/stacks/${id}/logs?${query}`)
}
