import { queryOptions, useQuery } from "@tanstack/react-query"

import {
  fetchRecentDeployments,
  fetchSiteDeployments,
  fetchSubscriptionDeployments,
  recentDeploymentsQueryKey,
  siteDeploymentsQueryKey,
  subscriptionDeploymentsQueryKey,
} from "../api"
import { hasActive } from "../lib/deployment"
import type { Deployment } from "../types"

const ACTIVE_POLL_MS = 2000
/** Picks up webhook-triggered deployments while the page is open. */
const IDLE_POLL_MS = 15000

function poll(data: Deployment[] | undefined) {
  return hasActive(data) ? ACTIVE_POLL_MS : IDLE_POLL_MS
}

/** Latest deployments of a site; refetches every 2 s while one is active, otherwise every 15 s. */
export function useSiteDeployments(domainId: number) {
  return useQuery({
    queryKey: siteDeploymentsQueryKey(domainId),
    queryFn: () => fetchSiteDeployments(domainId),
    refetchInterval: (query) => poll(query.state.data),
  })
}

export const subscriptionDeploymentsQuery = (subscriptionId: number) =>
  queryOptions({
    queryKey: subscriptionDeploymentsQueryKey(subscriptionId),
    queryFn: () => fetchSubscriptionDeployments(subscriptionId),
  })

/** Latest deployments across the sites of a subscription; same polling. */
export function useSubscriptionDeployments(subscriptionId: number) {
  return useQuery({
    ...subscriptionDeploymentsQuery(subscriptionId),
    refetchInterval: (query) => poll(query.state.data),
  })
}

/** Latest deployments across projects; same polling. */
export function useRecentDeployments(own: boolean) {
  return useQuery({
    queryKey: recentDeploymentsQueryKey(own),
    queryFn: () => fetchRecentDeployments(own),
    refetchInterval: (query) => poll(query.state.data),
  })
}
