import { apiRequest } from "@/lib/api-client"

import type { UpdatesView } from "./types"

export const updatesQueryKey = ["updates"] as const

export function fetchUpdates(): Promise<UpdatesView> {
  return apiRequest<UpdatesView>("/updates")
}

export function checkUpdates(): Promise<UpdatesView> {
  return apiRequest<UpdatesView>("/updates/check", { method: "POST" })
}

export function installUpdate(version: string): Promise<UpdatesView> {
  return apiRequest<UpdatesView>("/updates/install", {
    method: "POST",
    body: { version },
  })
}

export function setUpdateChecks(enabled: boolean): Promise<UpdatesView> {
  return apiRequest<UpdatesView>("/updates", {
    method: "PUT",
    body: { check_enabled: enabled },
  })
}
