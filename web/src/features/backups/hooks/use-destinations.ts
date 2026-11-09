import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"

import { actionsQueryKey } from "@/features/activity"

import {
  completeOauth,
  connectGoogle,
  createDestination,
  getGoogleStatus,
  listDestinations,
  removeDestination,
  testDestination,
  updateDestination,
} from "../api"
import type { DestinationUpdate } from "../types"

export const destinationsQueryKey = ["backup-destinations"] as const

export function useDestinations() {
  return useQuery({
    queryKey: destinationsQueryKey,
    queryFn: listDestinations,
  })
}

export function useGoogleStatus() {
  return useQuery({
    queryKey: [...destinationsQueryKey, "google"],
    queryFn: getGoogleStatus,
  })
}

function useRefreshDestinations() {
  const client = useQueryClient()
  return async () => {
    await client.invalidateQueries({ queryKey: destinationsQueryKey })
    await client.invalidateQueries({ queryKey: actionsQueryKey })
  }
}

export function useCreateDestination() {
  const refresh = useRefreshDestinations()
  return useMutation({ mutationFn: createDestination, onSuccess: refresh })
}

export function useUpdateDestination() {
  const refresh = useRefreshDestinations()
  return useMutation({
    mutationFn: (v: { id: number; body: DestinationUpdate }) =>
      updateDestination(v.id, v.body),
    onSuccess: refresh,
  })
}

export function useRemoveDestination() {
  const refresh = useRefreshDestinations()
  return useMutation({ mutationFn: removeDestination, onSuccess: refresh })
}

/** The test updates the destination's status, so the list is refreshed either way. */
export function useTestDestination() {
  const refresh = useRefreshDestinations()
  return useMutation({ mutationFn: testDestination, onSettled: refresh })
}

export function useConnectGoogle() {
  const refresh = useRefreshDestinations()
  return useMutation({ mutationFn: connectGoogle, onSettled: refresh })
}

export function useCompleteOauth() {
  const refresh = useRefreshDestinations()
  return useMutation({ mutationFn: completeOauth, onSettled: refresh })
}
