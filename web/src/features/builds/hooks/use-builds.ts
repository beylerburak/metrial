import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"

import { actionsQueryKey } from "@/features/activity"

import {
  buildsQueryKey,
  fetchBuilds,
  fetchSiteBuild,
  saveSiteBuild,
  siteBuildQueryKey,
} from "../api"

const QUEUE_POLL_MS = 3000

export function useSiteBuild(domainId: number) {
  return useQuery({
    queryKey: siteBuildQueryKey(domainId),
    queryFn: () => fetchSiteBuild(domainId),
  })
}

export function useSaveSiteBuild(domainId: number) {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: (memoryMb: number | null) => saveSiteBuild(domainId, memoryMb),
    onSuccess: (build) => {
      queryClient.setQueryData(siteBuildQueryKey(domainId), build)
      void queryClient.invalidateQueries({
        queryKey: siteBuildQueryKey(domainId),
      })
      void queryClient.invalidateQueries({ queryKey: actionsQueryKey })
    },
  })
}

/** Limits and the live queue (admin); refreshes every 3 s. */
export function useBuilds() {
  return useQuery({
    queryKey: buildsQueryKey,
    queryFn: fetchBuilds,
    refetchInterval: QUEUE_POLL_MS,
  })
}
