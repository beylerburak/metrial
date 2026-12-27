import { useMutation, useQueryClient } from "@tanstack/react-query"
import { toast } from "sonner"

import { fetchDomains } from "@/features/domains"
import { saveSiteGit } from "@/features/git-deploy"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { createSubscription } from "../api"
import { subscriptionsMessages } from "../messages"
import type { OwnProjectInput, Subscription } from "../types"

export type CreatedProject = {
  project: Subscription
  /** The site to open the repository panel of: its deploy key is needed next. */
  gitDomainId: number | null
}

/**
 * Creates a project without a customer or plan and connects its repository. A refused repository
 * does not undo the project: it is reported, and the project's repository panel opens to fix it.
 */
export function useCreateOwnProject() {
  const t = useMessages(subscriptionsMessages)
  const errorMessage = useErrorMessage()
  const queryClient = useQueryClient()

  return useMutation({
    mutationFn: async ({
      domain,
      php_enabled,
      git,
    }: OwnProjectInput): Promise<CreatedProject> => {
      const project = await createSubscription({
        customer_id: null,
        plan_id: null,
        domain,
        php_enabled,
      })
      if (!git) return { project, gitDomainId: null }
      let gitDomainId: number | null = null
      try {
        const domains = await fetchDomains(project.id)
        gitDomainId = domains.find((d) => d.kind === "main")?.id ?? null
        if (gitDomainId !== null) await saveSiteGit(gitDomainId, git)
      } catch (error) {
        toast.error(t.own.gitFailed(errorMessage(error)))
      }
      return { project, gitDomainId }
    },
    onSuccess: ({ project }) => {
      void queryClient.invalidateQueries()
      toast.success(t.created(project.domain))
    },
  })
}
