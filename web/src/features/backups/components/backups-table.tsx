import type { UseQueryResult } from "@tanstack/react-query"
import {
  ArchiveIcon,
  ArchiveRestoreIcon,
  DownloadIcon,
  KeyRoundIcon,
  Trash2Icon,
} from "lucide-react"
import type { ReactNode } from "react"

import {
  DataView,
  MutedCell,
  PrimaryCell,
  RowQuickAction,
  optionsFrom,
  type DataViewColumn,
  type DataViewFilter,
} from "@/components/shared/data-view"
import { RowActionsMenu } from "@/components/shared/row-actions-menu"
import { Badge } from "@/components/ui/badge"
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip"
import { useIsOperator } from "@/features/auth"
import { useMessages } from "@/i18n"
import { useFormatters } from "@/lib/use-formatters"
import { siteName } from "@/lib/project-name"

import { drillMessages } from "../drill-messages"
import type { Drill } from "../drill-types"
import { useFormatSize } from "../lib/use-format-size"
import { backupsMessages } from "../messages"
import type { Backup } from "../types"
import { DrillBadge } from "./drill-badge"

function StatusBadge({ backup }: { backup: Backup }) {
  const t = useMessages(backupsMessages)
  const { status, error, warning } = backup
  if (status === "succeeded" && warning)
    return (
      <Tooltip>
        <TooltipTrigger asChild>
          <span className="inline-flex">
            <Badge variant="warning" size="sm">
              {t.status.warning}
            </Badge>
          </span>
        </TooltipTrigger>
        <TooltipContent>{warning}</TooltipContent>
      </Tooltip>
    )
  if (status === "succeeded")
    return (
      <Badge variant="success" size="sm">
        {t.status.succeeded}
      </Badge>
    )
  if (status === "running")
    return (
      <Badge variant="info" size="sm">
        {t.status.running}
      </Badge>
    )
  const badge = (
    <Badge variant="destructive" size="sm">
      {t.status.failed}
    </Badge>
  )
  if (!error) return badge
  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <span className="inline-flex">{badge}</span>
      </TooltipTrigger>
      <TooltipContent>{error}</TooltipContent>
    </Tooltip>
  )
}

function destinationName(b: Backup, fallback: string) {
  return b.destination_name ?? (b.target === "s3" ? "S3" : fallback)
}

type Props = {
  query: UseQueryResult<Backup[]>
  /** The list is one subscription's: its domain column is redundant. */
  hideDomain?: boolean
  /**
   * The subscription's restore tests, newest first: adds a column with the result of the test
   * of each backup (only on one subscription's list).
   */
  drills?: Drill[]
  /** Shown in the empty state (create the first backup). */
  emptyAction?: ReactNode
  onRestore: (backup: Backup) => void
  onRemove: (backup: Backup) => void
  onRecoveryKey: (backup: Backup) => void
}

export function BackupsTable({
  query,
  hideDomain,
  drills,
  emptyAction,
  onRestore,
  onRemove,
  onRecoveryKey,
}: Props) {
  const t = useMessages(backupsMessages)
  const tDrill = useMessages(drillMessages)
  const isOperator = useIsOperator()
  /** A server backup plan's copy is the operator's: customers cannot delete it. */
  const locked = (b: Backup) => !isOperator && b.plan_id != null
  const { formatDateTime } = useFormatters()
  const formatSize = useFormatSize()
  /** The newest test of a backup (a running one counts). */
  const drillOf = (b: Backup) => drills?.find((d) => d.backup_id === b.id)

  const columns: DataViewColumn<Backup>[] = [
    {
      id: "date",
      header: t.columns.date,
      width: "minmax(12rem,2fr)",
      hideable: false,
      sortValue: (b) => b.created_at,
      cell: (b) => (
        <PrimaryCell
          icon={ArchiveIcon}
          title={formatDateTime(b.created_at)}
          subtitle={
            hideDomain ? t.mode[b.mode ?? "archive"] : siteName(b.domain)
          }
        />
      ),
    },
    ...(hideDomain
      ? []
      : [
          {
            id: "domain",
            header: t.columns.domain,
            width: "minmax(8rem,1fr)",
            hideBelow: "md" as const,
            defaultHidden: true,
            sortValue: (b: Backup) => siteName(b.domain),
            cell: (b: Backup) => <MutedCell>{siteName(b.domain)}</MutedCell>,
          },
        ]),
    {
      id: "size",
      header: t.columns.size,
      width: "max-content",
      align: "right",
      hideBelow: "sm",
      sortValue: (b) => b.size_bytes,
      cell: (b) =>
        b.status !== "succeeded" ? (
          <MutedCell>—</MutedCell>
        ) : b.mode === "incremental" && b.stats?.bytes_added !== undefined ? (
          <span className="flex flex-col items-end text-sm tabular-nums">
            <span className="text-foreground">
              {t.sizeUploaded(formatSize(b.stats.bytes_added))}
            </span>
            <span className="text-[13px] leading-[18px] text-secondary">
              {t.sizeTotal(formatSize(b.stats.bytes ?? b.size_bytes))}
            </span>
          </span>
        ) : (
          <MutedCell className="tabular-nums">
            {formatSize(b.size_bytes)}
          </MutedCell>
        ),
    },
    {
      id: "status",
      header: t.columns.status,
      width: "max-content",
      sortValue: (b) => b.status,
      cell: (b) => <StatusBadge backup={b} />,
    },
    ...(drills
      ? [
          {
            id: "restoreTest",
            header: tDrill.columns.restoreTest,
            width: "max-content",
            hideBelow: "md" as const,
            sortValue: (b: Backup) => drillOf(b)?.status ?? "",
            cell: (b: Backup) => {
              const d = drillOf(b)
              if (!d) return <MutedCell>—</MutedCell>
              const badge = <DrillBadge status={d.status} />
              if (d.status === "running" || !d.finished_at) return badge
              return (
                <Tooltip>
                  <TooltipTrigger asChild>
                    <span className="inline-flex">{badge}</span>
                  </TooltipTrigger>
                  <TooltipContent>
                    {d.status === "failed" && d.error
                      ? d.error
                      : formatDateTime(d.finished_at)}
                  </TooltipContent>
                </Tooltip>
              )
            },
          },
        ]
      : []),
    {
      id: "destination",
      header: t.columns.destination,
      width: "max-content",
      hideBelow: "lg",
      sortValue: (b) => destinationName(b, t.localStorage),
      cell: (b) => <MutedCell>{destinationName(b, t.localStorage)}</MutedCell>,
    },
    {
      id: "mode",
      header: t.columns.mode,
      width: "max-content",
      hideBelow: "lg",
      sortValue: (b) => b.mode ?? "archive",
      cell: (b) => <MutedCell>{t.mode[b.mode ?? "archive"]}</MutedCell>,
    },
  ]

  const filters: DataViewFilter<Backup>[] = [
    {
      id: "status",
      label: t.columns.status,
      pinned: true,
      options: (["succeeded", "running", "failed"] as const).map((value) => ({
        value,
        label: t.status[value],
      })),
      value: (b) => b.status,
    },
    ...(hideDomain
      ? []
      : [
          {
            id: "domain",
            label: t.columns.domain,
            pinned: true,
            options: (rows: Backup[]) =>
              optionsFrom(rows, (b) => siteName(b.domain)),
            value: (b: Backup) => siteName(b.domain),
          },
        ]),
    {
      id: "destination",
      label: t.columns.destination,
      options: (rows) =>
        optionsFrom(rows, (b) => destinationName(b, t.localStorage)),
      value: (b) => destinationName(b, t.localStorage),
    },
    {
      id: "mode",
      label: t.columns.mode,
      options: (["incremental", "archive"] as const).map((value) => ({
        value,
        label: t.mode[value],
      })),
      value: (b) => b.mode ?? "archive",
    },
    {
      id: "created",
      kind: "date",
      label: t.filter.created,
      value: (b) => b.created_at,
    },
  ]

  return (
    <DataView
      id={hideDomain ? "subscription-backups" : "backups"}
      urlPrefix={hideDomain ? "bk" : undefined}
      query={query}
      columns={columns}
      filters={filters}
      getRowId={(b) => b.id}
      rowLabel={(b) => `${siteName(b.domain)} ${formatDateTime(b.created_at)}`}
      search={(b) =>
        `${siteName(b.domain)} ${destinationName(b, t.localStorage)}`
      }
      searchPlaceholder={t.search}
      defaultSort={{ id: "date", desc: true }}
      empty={{
        icon: <ArchiveIcon />,
        title: t.empty.title,
        description: t.empty.description,
        action: emptyAction,
      }}
      rowActions={(b) => (
        <>
          <RowQuickAction
            label={t.restore}
            icon={ArchiveRestoreIcon}
            disabled={b.status !== "succeeded"}
            onClick={() => onRestore(b)}
          />
          <RowActionsMenu
            label={t.actionsFor(siteName(b.domain), b.id)}
            actions={[
              {
                label: t.download,
                icon: DownloadIcon,
                disabled: b.status !== "succeeded",
                onSelect: () => {
                  window.location.href = `/api/backups/${b.id}/download`
                },
              },
              {
                label: t.restore,
                icon: ArchiveRestoreIcon,
                disabled: b.status !== "succeeded",
                onSelect: () => onRestore(b),
              },
              ...(b.mode === "incremental"
                ? [
                    {
                      label: t.recoveryKey.action,
                      icon: KeyRoundIcon,
                      disabled: b.status !== "succeeded",
                      onSelect: () => onRecoveryKey(b),
                    },
                  ]
                : []),
              {
                label: locked(b) ? t.removePlanLocked : t.remove,
                icon: Trash2Icon,
                destructive: true,
                disabled: b.status === "running" || locked(b),
                onSelect: () => onRemove(b),
              },
            ]}
          />
        </>
      )}
    />
  )
}
