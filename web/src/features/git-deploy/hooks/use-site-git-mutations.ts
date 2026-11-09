import { useMutation, useQueryClient } from "@tanstack/react-query"
import { toast } from "sonner"

import { actionsQueryKey } from "@/features/activity"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import {
  disconnectSiteGit,
  gitQueryKeys,
  rollbackDeployment,
  saveSiteGit,
  startDeployment,
} from "../api"
import { gitDeployMessages } from "../messages"
import type { SiteGitInput } from "../types"

/** Refreshes the site, the subscription overview, the histories and the activity log. */
function useRefresh() {
  const queryClient = useQueryClient()
  return () => {
    for (const queryKey of [...gitQueryKeys, actionsQueryKey]) {
      void queryClient.invalidateQueries({ queryKey })
    }
  }
}

/** Connects a repository to the site or changes its settings. */
export function useSaveSiteGit(domainId: number) {
  const refresh = useRefresh()
  const t = useMessages(gitDeployMessages)

  return useMutation({
    mutationFn: (repo: SiteGitInput) => saveSiteGit(domainId, repo),
    onSuccess: () => {
      refresh()
      toast.success(t.saved)
    },
  })
}

export function useDisconnectSiteGit(domainId: number, domain: string) {
  const refresh = useRefresh()
  const t = useMessages(gitDeployMessages)

  return useMutation({
    mutationFn: () => disconnectSiteGit(domainId, domain),
    onSuccess: () => {
      refresh()
      toast.success(t.disconnected)
    },
  })
}

/** "Deploy now": queues a manual deployment and starts the list polling. */
export function useStartDeployment(domainId: number) {
  const refresh = useRefresh()
  const t = useMessages(gitDeployMessages)
  const errorMessage = useErrorMessage()

  return useMutation({
    mutationFn: () => startDeployment(domainId),
    onSuccess: () => {
      toast.success(t.deployStarted)
      refresh()
    },
    onError: (error) =>
      toast.error(errorMessage(error, { 409: t.deployConflict })),
  })
}

/** Makes an earlier release live again. */
export function useRollback() {
  const refresh = useRefresh()
  const t = useMessages(gitDeployMessages)

  return useMutation({
    mutationFn: (deploymentId: number) => rollbackDeployment(deploymentId),
    onSuccess: () => {
      toast.success(t.rollback.started)
      refresh()
    },
  })
}
