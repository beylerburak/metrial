import { useQueryClient } from "@tanstack/react-query"
import { useEffect } from "react"

import { appsQuery } from "@/features/apps"
import { domainsQuery } from "@/features/domains"
import {
  subscriptionDeploymentsQuery,
  subscriptionEnvQuery,
  subscriptionGitQuery,
} from "@/features/git-deploy"
import { stacksQuery } from "@/features/stacks"

/** Loads what the main tabs show once the record is there, so opening one does not blink. */
export function usePrefetchTabs(id: number | undefined) {
  const queryClient = useQueryClient()

  useEffect(() => {
    if (id === undefined) return
    // Already loaded a moment ago (or by the open tab): not again.
    const staleTime = 30_000
    void queryClient.prefetchQuery({ ...domainsQuery(id), staleTime })
    void queryClient.prefetchQuery({ ...appsQuery(id), staleTime })
    void queryClient.prefetchQuery({ ...stacksQuery(id), staleTime })
    void queryClient.prefetchQuery({ ...subscriptionGitQuery(id), staleTime })
    void queryClient.prefetchQuery({
      ...subscriptionDeploymentsQuery(id),
      staleTime,
    })
    void queryClient.prefetchQuery({ ...subscriptionEnvQuery(id), staleTime })
  }, [id, queryClient])
}
