import type { UseQueryResult } from "@tanstack/react-query"
import {
  FileTextIcon,
  GitCommitHorizontalIcon,
  RocketIcon,
  Undo2Icon,
} from "lucide-react"

import {
  DataView,
  DateCell,
  MutedCell,
  PrimaryCell,
  RowQuickAction,
  optionsFrom,
  type DataViewColumn,
  type DataViewFilter,
} from "@/components/shared/data-view"
import {
  RowActionsMenu,
  type RowAction,
} from "@/components/shared/row-actions-menu"
import { SectionHeader } from "@/components/shared/section-card"
import { Badge } from "@/components/ui/badge"
import { useMessages } from "@/i18n"
import { siteName } from "@/lib/project-name"

import { formatDuration, shortSha } from "../lib/deployment"
import { gitDeployMessages } from "../messages"
import type {
  Deployment,
  DeploymentKind,
  DeploymentStatus,
  DeploymentTrigger,
} from "../types"
import {
  DeploymentStatusBadge,
  DeploymentStatusNote,
} from "./deployment-status-badge"

type DeploymentsCardProps = {
  query: UseQueryResult<Deployment[]>
  onOpen: (id: number) => void
  /** Asks to make the release of this deployment live again. */
  onRollback: (id: number) => void
  /** Adds the site column (lists across several sites). */
  showSite?: boolean
  title?: string
  description?: string
  /** Rows before "Load more"; 0 (default) shows all. */
  pageSize?: number
  /** `false` leaves out search and filters (short lists). */
  toolbar?: boolean
  /** Distinguishes two lists on one page in the URL. */
  urlPrefix?: string
}

const STATUSES: DeploymentStatus[] = [
  "queued",
  "running",
  "succeeded",
  "failed",
]
const TRIGGERS: DeploymentTrigger[] = ["manual", "webhook"]
const KINDS: DeploymentKind[] = ["deploy", "rollback"]

/** Recent deployments; a row opens its log, finished releases that are kept can be rolled back. */
export function DeploymentsCard({
  query,
  onOpen,
  onRollback,
  showSite = false,
  title,
  description,
  urlPrefix = "gd",
  pageSize = 0,
  toolbar = true,
}: DeploymentsCardProps) {
  const { deployments: t, rollback } = useMessages(gitDeployMessages)

  const columns: DataViewColumn<Deployment>[] = [
    {
      id: "commit",
      header: t.columns.commit,
      width: "minmax(12rem,2fr)",
      hideable: false,
      cell: (d) => (
        <PrimaryCell
          icon={GitCommitHorizontalIcon}
          title={
            d.kind === "rollback" && d.release_of !== null
              ? t.rollbackOf(d.release_of)
              : d.commit_message?.split("\n")[0] || t.noCommit
          }
          subtitle={[
            showSite ? siteName(d.domain) : null,
            `#${d.id}`,
            d.commit_sha ? shortSha(d.commit_sha) : null,
          ]
            .filter(Boolean)
            .join(" · ")}
        />
      ),
      sortValue: (d) => d.id,
    },
    {
      id: "status",
      header: t.columns.status,
      width: "max-content",
      cell: (d) => (
        <span className="flex flex-col gap-0.5">
          <span className="flex items-center gap-1.5">
            <DeploymentStatusBadge status={d.status} />
            {d.live ? (
              <Badge size="sm" variant="primary">
                {t.live}
              </Badge>
            ) : null}
          </span>
          <DeploymentStatusNote deployment={d} />
        </span>
      ),
      sortValue: (d) => d.status,
    },
    {
      id: "kind",
      header: t.columns.kind,
      width: "max-content",
      hideBelow: "md",
      cell: (d) => <MutedCell>{t.kind[d.kind]}</MutedCell>,
      sortValue: (d) => d.kind,
    },
    {
      id: "trigger",
      header: t.columns.trigger,
      width: "max-content",
      hideBelow: "md",
      cell: (d) => <MutedCell>{t.trigger[d.trigger]}</MutedCell>,
      sortValue: (d) => d.trigger,
    },
    {
      id: "started",
      header: t.columns.started,
      width: "max-content",
      hideBelow: "sm",
      cell: (d) => <DateCell value={d.created_at} relative />,
      sortValue: (d) => d.created_at,
    },
    {
      id: "duration",
      header: t.columns.duration,
      width: "max-content",
      align: "right",
      hideBelow: "sm",
      cell: (d) => (
        <MutedCell mono>
          {formatDuration(d.started_at, d.finished_at) || "—"}
        </MutedCell>
      ),
      sortValue: (d) =>
        d.started_at && d.finished_at
          ? Date.parse(d.finished_at) - Date.parse(d.started_at)
          : null,
    },
  ]

  const filters: DataViewFilter<Deployment>[] = [
    {
      id: "status",
      label: t.columns.status,
      pinned: true,
      options: STATUSES.map((value) => ({ value, label: t.status[value] })),
      value: (d) => d.status,
    },
    ...(showSite
      ? [
          {
            id: "site",
            label: t.columns.site,
            pinned: true,
            options: (rows: Deployment[]) =>
              optionsFrom(rows, (d) => siteName(d.domain)),
            value: (d: Deployment) => siteName(d.domain),
          },
        ]
      : []),
    {
      id: "kind",
      label: t.columns.kind,
      options: KINDS.map((value) => ({ value, label: t.kind[value] })),
      value: (d) => d.kind,
    },
    {
      id: "trigger",
      label: t.columns.trigger,
      options: TRIGGERS.map((value) => ({ value, label: t.trigger[value] })),
      value: (d) => d.trigger,
    },
    {
      id: "started",
      kind: "date",
      label: t.columns.started,
      value: (d) => d.created_at,
    },
  ]

  return (
    <section className="flex min-w-0 flex-col gap-3">
      <SectionHeader
        title={title ?? t.title}
        description={description ?? t.description}
      />
      <DataView
        id={showSite ? "git-deployments-all" : "git-deployments"}
        urlPrefix={urlPrefix}
        query={query}
        columns={columns}
        filters={filters}
        getRowId={(d) => d.id}
        rowLabel={(d) => t.open(d.id)}
        onRowClick={(d) => onOpen(d.id)}
        search={(d) =>
          `${d.id} ${siteName(d.domain)} ${d.commit_sha ?? ""} ${d.commit_message ?? ""}`
        }
        searchPlaceholder={t.search}
        defaultSort={{ id: "started", desc: true }}
        pageSize={pageSize}
        toolbar={toolbar}
        empty={{
          icon: <RocketIcon />,
          title: t.emptyState.title,
          description: t.emptyState.description,
        }}
        rowActions={(d) => {
          const actions: RowAction[] = [
            {
              label: t.log,
              icon: FileTextIcon,
              onSelect: () => onOpen(d.id),
            },
            ...(d.can_rollback
              ? [
                  {
                    label: rollback.action,
                    icon: Undo2Icon,
                    onSelect: () => onRollback(d.id),
                  },
                ]
              : []),
          ]
          return (
            <>
              {d.can_rollback ? (
                <RowQuickAction
                  label={rollback.action}
                  icon={Undo2Icon}
                  onClick={() => onRollback(d.id)}
                />
              ) : null}
              <RowActionsMenu label={t.actionsFor(d.id)} actions={actions} />
            </>
          )
        }}
      />
    </section>
  )
}
