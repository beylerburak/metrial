import { useMutation, useQueryClient } from "@tanstack/react-query"
import { toast } from "sonner"

import { fetchDomains } from "@/features/domains"
import { saveSiteGit } from "@/features/git-deploy"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"
import { projectName } from "@/lib/project-name"

import { createSubscription } from "../api"
import { subscriptionsMessages } from "../messages"
import type { OwnProjectInput, ProjectKind, Subscription } from "../types"

export type CreatedProject = {
  project: Subscription
  /** The site to open the repository panel of: its deploy key is needed next. */
  gitDomainId: number | null
  kind: ProjectKind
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
      name,
      domain,
      kind,
      git,
      admin_only,
    }: OwnProjectInput): Promise<CreatedProject> => {
      const project = await createSubscription({
        customer_id: null,
        admin_only,
        plan_id: null,
        name,
        domain,
        php_enabled: kind === "php",
        features: kind === "php" ? ["php", "databases"] : [],
      })
      if (!git) return { project, kind, gitDomainId: null }
      let gitDomainId: number | null = null
      try {
        const domains = await fetchDomains(project.id)
        gitDomainId = domains.find((d) => d.kind === "main")?.id ?? null
        if (gitDomainId !== null) await saveSiteGit(gitDomainId, git)
      } catch (error) {
        toast.error(t.own.gitFailed(errorMessage(error)))
      }
      return { project, kind, gitDomainId }
    },
    onSuccess: ({ project }) => {
      void queryClient.invalidateQueries()
      toast.success(t.created(projectName(project)))
    },
  })
}
