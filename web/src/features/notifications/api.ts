import { apiRequest } from "@/lib/api-client"

import type { Notification, NotificationList } from "./types"

export const notificationsQueryKey = ["notifications"] as const

export function fetchNotifications(): Promise<NotificationList> {
  return apiRequest<NotificationList>("/notifications?limit=20")
}

export function markNotificationRead(id: number): Promise<Notification> {
  return apiRequest<Notification>(`/notifications/${id}/read`, {
    method: "POST",
  })
}

export function markAllNotificationsRead(): Promise<{ marked: number }> {
  return apiRequest<{ marked: number }>("/notifications/read", {
    method: "POST",
  })
}
