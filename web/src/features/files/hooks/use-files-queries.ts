import { keepPreviousData, useQuery } from "@tanstack/react-query"

import {
  fetchListing,
  fetchSubscriptionHeader,
  subscriptionHeaderQueryKey,
  fetchTextFile,
  fetchUsage,
  listingQueryKey,
  textFileQueryKey,
  usageQueryKey,
} from "../api"

export function useListing(subscriptionId: number, path: string) {
  return useQuery({
    queryKey: listingQueryKey(subscriptionId, path),
    queryFn: () => fetchListing(subscriptionId, path),
    placeholderData: keepPreviousData,
  })
}

export function useDiskUsage(subscriptionId: number) {
  return useQuery({
    queryKey: usageQueryKey(subscriptionId),
    queryFn: () => fetchUsage(subscriptionId),
  })
}

export function useTextFile(subscriptionId: number, path: string | null) {
  return useQuery({
    queryKey: textFileQueryKey(subscriptionId, path ?? ""),
    queryFn: () => fetchTextFile(subscriptionId, path ?? ""),
    enabled: path !== null,
    // The editor owns the text once loaded; never swap it under the cursor.
    staleTime: Infinity,
    gcTime: 0,
    refetchOnWindowFocus: false,
  })
}

export function useSubscriptionHeader(subscriptionId: number) {
  return useQuery({
    queryKey: subscriptionHeaderQueryKey(subscriptionId),
    queryFn: () => fetchSubscriptionHeader(subscriptionId),
  })
}
