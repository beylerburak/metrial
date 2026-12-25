import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"

import {
  checkUpdates,
  fetchUpdates,
  installUpdate,
  setUpdateChecks,
  updatesQueryKey,
} from "../api"
import type { UpdatesView } from "../types"

const IDLE_POLL_MS = 60 * 60_000
const RUNNING_POLL_MS = 2_000

/**
 * The update state (admins only: the server forbids everyone else). Read hourly and when the
 * window is focused; every 2 s while an update runs. The last answer is kept while the panel
 * restarts, so failed requests in between don't change what is shown.
 */
export function useUpdates() {
  return useQuery({
    queryKey: updatesQueryKey,
    queryFn: fetchUpdates,
    staleTime: 60_000,
    refetchOnWindowFocus: true,
    refetchInterval: (query) =>
      query.state.data?.run?.state === "running"
        ? RUNNING_POLL_MS
        : IDLE_POLL_MS,
    refetchIntervalInBackground: true,
  })
}

/** Puts a mutation's answer in the cache; a read still in flight would be older. */
function useStoreUpdates() {
  const client = useQueryClient()
  return async (view: UpdatesView) => {
    await client.cancelQueries({ queryKey: updatesQueryKey })
    client.setQueryData(updatesQueryKey, view)
  }
}

export function useCheckUpdates() {
  const store = useStoreUpdates()
  return useMutation({ mutationFn: checkUpdates, onSuccess: store })
}

export function useInstallUpdate() {
  const store = useStoreUpdates()
  const client = useQueryClient()
  return useMutation({
    mutationFn: installUpdate,
    onSuccess: store,
    // E.g. 409: someone else started it; show what the server has now.
    onError: () => client.invalidateQueries({ queryKey: updatesQueryKey }),
  })
}

export function useSetUpdateChecks() {
  const store = useStoreUpdates()
  return useMutation({ mutationFn: setUpdateChecks, onSuccess: store })
}
