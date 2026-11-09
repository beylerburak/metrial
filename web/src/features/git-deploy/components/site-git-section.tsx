import { GitBranchIcon } from "lucide-react"
import { useState } from "react"

import { Callout } from "@/components/shared/callout"
import { QueryBoundary } from "@/components/shared/query-boundary"
import { SectionHeader } from "@/components/shared/section-card"
import { Button } from "@/components/ui/button"
import { useMessages } from "@/i18n"

import { useDeploymentToasts } from "../hooks/use-deployment-toasts"
import { useSiteDeployments } from "../hooks/use-deployments"
import { useSiteGit } from "../hooks/use-site-git"
import { hasActive } from "../lib/deployment"
import { gitDeployMessages } from "../messages"
import type { SiteGit } from "../types"
import { ConnectRepositoryDialog } from "./connect-repository-dialog"
import { DeploymentLogSheet } from "./deployment-log-sheet"
import { DeploymentsCard } from "./deployments-card"
import { GitRepoCard } from "./git-repo-card"
import { RollbackDialog } from "./rollback-dialog"

type SiteGitSectionProps = {
  domainId: number
  /** Suspended subscriptions refuse deployments. */
  suspended: boolean
}

/** Git deploy of one site: connect form, repository card and the deployment history. */
export function SiteGitSection({ domainId, suspended }: SiteGitSectionProps) {
  const git = useSiteGit(domainId)

  return (
    <QueryBoundary query={git} skeleton="section">
      {(connected) =>
        connected ? (
          <Connected git={connected} suspended={suspended} />
        ) : (
          <NotConnected domainId={domainId} />
        )
      }
    </QueryBoundary>
  )
}

function NotConnected({ domainId }: { domainId: number }) {
  const t = useMessages(gitDeployMessages)
  const [open, setOpen] = useState(false)

  return (
    <section className="flex min-w-0 flex-col gap-3">
      <SectionHeader title={t.title} />
      <Callout
        icon={GitBranchIcon}
        lead={t.notConnected}
        action={
          <Button variant="outline" size="sm" onClick={() => setOpen(true)}>
            {t.connect}
          </Button>
        }
      >
        {t.description}
      </Callout>
      <ConnectRepositoryDialog
        domainId={domainId}
        repo={null}
        open={open}
        onOpenChange={setOpen}
      />
    </section>
  )
}

function Connected({ git, suspended }: { git: SiteGit; suspended: boolean }) {
  const deployments = useSiteDeployments(git.domain_id)
  const [openId, setOpenId] = useState<number | null>(null)
  const [rollbackId, setRollbackId] = useState<number | null>(null)
  useDeploymentToasts(deployments.data)

  return (
    <>
      <GitRepoCard
        git={git}
        busy={hasActive(deployments.data)}
        suspended={suspended}
      />
      <DeploymentsCard
        query={deployments}
        onOpen={setOpenId}
        onRollback={setRollbackId}
      />
      <DeploymentLogSheet
        deploymentId={openId}
        onClose={() => setOpenId(null)}
      />
      <RollbackDialog
        deploymentId={rollbackId}
        onClose={() => setRollbackId(null)}
      />
    </>
  )
}
