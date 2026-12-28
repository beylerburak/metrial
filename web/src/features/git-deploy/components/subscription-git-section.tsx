import { GitBranchIcon, SettingsIcon } from "lucide-react"
import { useState } from "react"

import {
  DataView,
  MutedCell,
  PrimaryCell,
  RowQuickAction,
  type DataViewColumn,
} from "@/components/shared/data-view"
import {
  RowActionsMenu,
  type RowAction,
} from "@/components/shared/row-actions-menu"
import { SectionCard } from "@/components/shared/section-card"
import { Button } from "@/components/ui/button"
import { useMessages } from "@/i18n"
import { siteName } from "@/lib/project-name"

import { useDeploymentToasts } from "../hooks/use-deployment-toasts"
import { useSubscriptionDeployments } from "../hooks/use-deployments"
import { useSubscriptionGit } from "../hooks/use-site-git"
import { isActive } from "../lib/deployment"
import { gitDeployMessages } from "../messages"
import type { SiteGit } from "../types"
import { DeployButton } from "./deploy-button"
import { DeploymentLogSheet } from "./deployment-log-sheet"
import { DeploymentStatusBadge } from "./deployment-status-badge"
import { DeploymentsCard } from "./deployments-card"
import { RollbackDialog } from "./rollback-dialog"

type SubscriptionGitSectionProps = {
  subscriptionId: number
  suspended: boolean
  /** Opens the git settings of a site (its domain's peek). */
  onOpenSite: (domainId: number) => void
  /** Goes to the domains list when no site deploys from git yet. */
  onOpenDomains: () => void
  /** Connects a repository right here instead (an own project's main site). */
  onConnect?: () => void
}

/** Sites of a subscription that deploy from git, and the deployments across them. */
export function SubscriptionGitSection({
  subscriptionId,
  suspended,
  onOpenSite,
  onOpenDomains,
  onConnect,
}: SubscriptionGitSectionProps) {
  const t = useMessages(gitDeployMessages)
  const sites = useSubscriptionGit(subscriptionId)
  const deployments = useSubscriptionDeployments(subscriptionId)
  const [openId, setOpenId] = useState<number | null>(null)
  const [rollbackId, setRollbackId] = useState<number | null>(null)
  useDeploymentToasts(deployments.data)

  const busyDomains = new Set(
    (deployments.data ?? [])
      .filter((d) => isActive(d.status))
      .map((d) => d.domain_id)
  )

  const c = t.overview.columns
  const columns: DataViewColumn<SiteGit>[] = [
    {
      id: "site",
      header: c.site,
      width: "minmax(12rem,2fr)",
      hideable: false,
      cell: (g) => (
        <PrimaryCell
          icon={GitBranchIcon}
          title={siteName(g.domain)}
          subtitle={g.url}
        />
      ),
      sortValue: (g) => siteName(g.domain),
    },
    {
      id: "branch",
      header: c.branch,
      width: "max-content",
      hideBelow: "sm",
      cell: (g) => <MutedCell>{g.branch}</MutedCell>,
      sortValue: (g) => g.branch,
    },
    {
      id: "subdir",
      header: c.subdir,
      width: "minmax(6rem,1fr)",
      hideBelow: "md",
      cell: (g) => <MutedCell mono>{g.subdir || t.subdirRoot}</MutedCell>,
      sortValue: (g) => g.subdir,
    },
    {
      id: "last",
      header: c.last,
      width: "max-content",
      cell: (g) => {
        const d = g.last_deployment
        return d ? (
          <DeploymentStatusBadge status={d.status} />
        ) : (
          <MutedCell>{t.overview.noDeployment}</MutedCell>
        )
      },
      sortValue: (g) => g.last_deployment?.status,
    },
  ]

  return (
    <>
      <SectionCard
        title={t.overview.sites}
        description={t.overview.sitesDescription}
        as="div"
        bare
      >
        <DataView
          id="git-sites"
          urlPrefix="gs"
          query={sites}
          columns={columns}
          getRowId={(g) => g.domain_id}
          rowLabel={(g) => siteName(g.domain)}
          onRowClick={(g) => onOpenSite(g.domain_id)}
          search={(g) =>
            `${siteName(g.domain)} ${g.url} ${g.branch} ${g.subdir}`
          }
          defaultSort={{ id: "site", desc: false }}
          pageSize={0}
          empty={{
            icon: <GitBranchIcon />,
            title: t.overview.emptyTitle,
            description: onConnect
              ? t.overview.connectDescription
              : t.overview.emptyDescription,
            action: onConnect ? (
              <Button onClick={onConnect}>{t.overview.connect}</Button>
            ) : (
              <Button variant="outline" onClick={onOpenDomains}>
                {t.overview.openDomains}
              </Button>
            ),
          }}
          rowActions={(g) => {
            const actions: RowAction[] = [
              {
                label: t.overview.settings,
                icon: SettingsIcon,
                onSelect: () => onOpenSite(g.domain_id),
              },
            ]
            return (
              <>
                <DeployButton
                  variant="outline"
                  size="sm"
                  aria-label={t.overview.deployFor(siteName(g.domain))}
                  domainId={g.domain_id}
                  busy={busyDomains.has(g.domain_id)}
                  suspended={suspended}
                />
                <RowQuickAction
                  label={t.overview.settings}
                  icon={SettingsIcon}
                  onClick={() => onOpenSite(g.domain_id)}
                />
                <RowActionsMenu
                  label={t.overview.deployFor(siteName(g.domain))}
                  actions={actions}
                />
              </>
            )
          }}
        />
      </SectionCard>
      {(sites.data?.length ?? 0) > 0 ? (
        <>
          <DeploymentsCard
            query={deployments}
            onOpen={setOpenId}
            onRollback={setRollbackId}
            showSite
            description={t.overview.deploymentsDescription}
            urlPrefix="gd"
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
      ) : null}
    </>
  )
}
