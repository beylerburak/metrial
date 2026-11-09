import { apiRequest } from "@/lib/api-client"

import type { NetworkView, SettingsChanges, SettingsView } from "./types"

export const settingsQueryKey = ["settings"] as const
export const networkQueryKey = ["settings", "network"] as const

export function fetchSettings(): Promise<SettingsView> {
  return apiRequest<SettingsView>("/settings")
}

export function updateSettings(values: SettingsChanges): Promise<SettingsView> {
  return apiRequest<SettingsView>("/settings", {
    method: "PUT",
    body: { values },
  })
}

export function sendSmtpTest(
  to: string
): Promise<{ sent: boolean; to: string }> {
  return apiRequest("/settings/smtp-test", { method: "POST", body: { to } })
}

export function fetchNetwork(): Promise<NetworkView> {
  return apiRequest<NetworkView>("/settings/network")
}
