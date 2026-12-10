import { useQuery } from "@tanstack/react-query"

import { attentionQueryKey, fetchAttention } from "../api"

/** Everything that needs a look across the server (admin and staff); polled every minute. */
export function useAttention(enabled = true) {
  return useQuery({
    queryKey: attentionQueryKey,
    queryFn: fetchAttention,
    refetchInterval: 60_000,
    enabled,
  })
}
