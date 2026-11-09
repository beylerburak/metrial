import type { UseQueryResult } from "@tanstack/react-query"
import { DownloadIcon } from "lucide-react"

import {
  DataView,
  DateCell,
  MutedCell,
  PrimaryCell,
  type DataViewColumn,
  type DataViewFilter,
} from "@/components/shared/data-view"
import { Progress } from "@/components/ui/progress"
import { useLocalizedPath, useMessages } from "@/i18n"

import { importMessages } from "../messages"
import type { RunStatus, RunSummary } from "../types"
import { RunStatusBadge } from "./run-status-badge"

export function RunsTable({ query }: { query: UseQueryResult<RunSummary[]> }) {
  const t = useMessages(importMessages).runs
  const localize = useLocalizedPath()

  const columns: DataViewColumn<RunSummary>[] = [
    {
      id: "domain",
      header: t.columns.domain,
      width: "minmax(12rem,2fr)",
      hideable: false,
      sortValue: (r) => r.source_key,
      cell: (r) => (
        <PrimaryCell
          icon={DownloadIcon}
          title={r.source_key}
          subtitle={`#${r.id} · ${r.actor}`}
        />
      ),
    },
    {
      id: "id",
      header: t.columns.id,
      width: "max-content",
      hideBelow: "lg",
      defaultHidden: true,
      sortValue: (r) => r.id,
      cell: (r) => <MutedCell className="tabular-nums">#{r.id}</MutedCell>,
    },
    {
      id: "status",
      header: t.columns.status,
      width: "max-content",
      sortValue: (r) => r.status,
      cell: (r) => <RunStatusBadge status={r.status} />,
    },
    {
      id: "progress",
      header: t.columns.progress,
      width: "max-content",
      hideBelow: "sm",
      sortValue: (r) => (r.steps_total ? r.steps_done / r.steps_total : 0),
      cell: (r) => (
        <div className="flex items-center gap-2">
          <Progress
            className="w-20"
            value={r.steps_total ? (r.steps_done / r.steps_total) * 100 : 0}
          />
          <span className="text-secondary tabular-nums">
            {t.progress(r.steps_done, r.steps_total)}
          </span>
        </div>
      ),
    },
    {
      id: "started",
      header: t.columns.started,
      width: "max-content",
      align: "right",
      hideBelow: "md",
      sortValue: (r) => r.started_at ?? r.created_at,
      cell: (r) => (
        <DateCell value={r.started_at} relative empty={t.queuedYet} />
      ),
    },
    {
      id: "actor",
      header: t.columns.actor,
      width: "max-content",
      hideBelow: "xl",
      defaultHidden: true,
      sortValue: (r) => r.actor,
      cell: (r) => <MutedCell>{r.actor}</MutedCell>,
    },
  ]

  const filters: DataViewFilter<RunSummary>[] = [
    {
      id: "status",
      label: t.columns.status,
      pinned: true,
      options: (
        ["queued", "running", "done", "failed", "cancelled"] as RunStatus[]
      ).map((value) => ({ value, label: t.status[value] })),
      value: (r) => r.status,
    },
    {
      id: "started",
      kind: "date",
      label: t.startedFilter,
      value: (r) => r.started_at ?? r.created_at,
    },
  ]

  return (
    <DataView
      id="import-runs"
      query={query}
      columns={columns}
      filters={filters}
      getRowId={(r) => r.id}
      rowHref={(r) => localize(`/settings/import/runs/${r.id}`)}
      rowLabel={(r) => r.source_key}
      search={(r) => `${r.source_key} ${r.actor} #${r.id}`}
      searchPlaceholder={t.search}
      defaultSort={{ id: "started", desc: true }}
      empty={{
        icon: <DownloadIcon />,
        title: t.empty.title,
        description: t.empty.description,
      }}
    />
  )
}
