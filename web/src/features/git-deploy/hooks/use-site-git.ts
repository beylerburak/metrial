import { queryOptions, useQuery } from "@tanstack/react-query"

import {
  fetchSiteGit,
  fetchSubscriptionGit,
  siteGitQueryKey,
  subscriptionGitQueryKey,
} from "../api"

export function useSiteGit(domainId: number) {
  return useQuery({
    queryKey: siteGitQueryKey(domainId),
    queryFn: () => fetchSiteGit(domainId),
  })
}

export const subscriptionGitQuery = (subscriptionId: number) =>
  queryOptions({
    queryKey: subscriptionGitQueryKey(subscriptionId),
    queryFn: () => fetchSubscriptionGit(subscriptionId),
  })

/** The sites of a subscription that have a repository. */
export function useSubscriptionGit(subscriptionId: number) {
  return useQuery(subscriptionGitQuery(subscriptionId))
}
