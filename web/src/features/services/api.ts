import { apiRequest } from "@/lib/api-client"

import type {
  ConfigTest,
  ServicesList,
  ServiceVerb,
  ServiceView,
} from "./types"

export const servicesQueryKey = ["services"] as const

export function fetchServices(): Promise<ServicesList> {
  return apiRequest<ServicesList>("/services")
}

export function runServiceAction({
  name,
  verb,
}: {
  name: string
  verb: ServiceVerb
}): Promise<ServiceView> {
  return apiRequest<ServiceView>(
    `/services/${encodeURIComponent(name)}/action`,
    { method: "POST", body: { verb } }
  )
}

export function testServiceConfig(name: string): Promise<ConfigTest> {
  return apiRequest<ConfigTest>(`/services/${encodeURIComponent(name)}/test`, {
    method: "POST",
  })
}
