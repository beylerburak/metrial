import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"

import { actionsQueryKey } from "@/features/activity"

import {
  fetchNotifications,
  markAllNotificationsRead,
  markNotificationRead,
  notificationsQueryKey,
} from "../api"

/** How often the bell asks for news. */
const POLL_MS = 30_000

export function useNotifications() {
  return useQuery({
    queryKey: notificationsQueryKey,
    queryFn: fetchNotifications,
    refetchInterval: POLL_MS,
    refetchOnWindowFocus: true,
  })
}

function useRefresh() {
  const queryClient = useQueryClient()
  return () => {
    void queryClient.invalidateQueries({ queryKey: notificationsQueryKey })
    void queryClient.invalidateQueries({ queryKey: actionsQueryKey })
  }
}

export function useMarkNotificationRead() {
  const refresh = useRefresh()
  return useMutation({ mutationFn: markNotificationRead, onSuccess: refresh })
}

export function useMarkAllNotificationsRead() {
  const refresh = useRefresh()
  return useMutation({
    mutationFn: markAllNotificationsRead,
    onSuccess: refresh,
  })
}
