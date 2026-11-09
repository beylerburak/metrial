import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"

import { actionsQueryKey } from "@/features/activity"

import { getCloudflare, refreshCloudflare, setCloudflare } from "../api"

const queryKey = ["cloudflare"]

export function useCloudflare() {
  return useQuery({ queryKey, queryFn: getCloudflare })
}

function useInvalidate() {
  const client = useQueryClient()
  return () =>
    Promise.all([
      client.invalidateQueries({ queryKey }),
      client.invalidateQueries({ queryKey: actionsQueryKey }),
    ])
}

export function useSetCloudflare() {
  const invalidate = useInvalidate()
  return useMutation({ mutationFn: setCloudflare, onSettled: invalidate })
}

export function useRefreshCloudflare() {
  const invalidate = useInvalidate()
  return useMutation({ mutationFn: refreshCloudflare, onSettled: invalidate })
}
