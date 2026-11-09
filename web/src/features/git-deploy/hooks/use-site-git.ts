import { useQuery } from "@tanstack/react-query"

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

/** The sites of a subscription that have a repository. */
export function useSubscriptionGit(subscriptionId: number) {
  return useQuery({
    queryKey: subscriptionGitQueryKey(subscriptionId),
    queryFn: () => fetchSubscriptionGit(subscriptionId),
  })
}
