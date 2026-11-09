import { apiRequest } from "@/lib/api-client"

import type { ChannelChanges, NewChannel, NotificationChannel } from "./types"

export const channelsQueryKey = ["notification-channels"] as const

export function fetchChannels(): Promise<NotificationChannel[]> {
  return apiRequest<NotificationChannel[]>("/notification-channels")
}

export function createChannel(input: NewChannel): Promise<NotificationChannel> {
  return apiRequest<NotificationChannel>("/notification-channels", {
    method: "POST",
    body: input,
  })
}

export function updateChannel({
  id,
  changes,
}: {
  id: number
  changes: ChannelChanges
}): Promise<NotificationChannel> {
  return apiRequest<NotificationChannel>(`/notification-channels/${id}`, {
    method: "PUT",
    body: changes,
  })
}

export function removeChannel(id: number): Promise<NotificationChannel> {
  return apiRequest<NotificationChannel>(`/notification-channels/${id}`, {
    method: "DELETE",
  })
}

export function testChannel(
  id: number
): Promise<{ sent: boolean; channel: string }> {
  return apiRequest(`/notification-channels/${id}/test`, { method: "POST" })
}
