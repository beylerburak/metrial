import type { UseQueryResult } from "@tanstack/react-query"
import { DatabaseIcon } from "lucide-react"
import type { ReactNode } from "react"
import { Link } from "react-router"

import {
  DataView,
  DateCell,
  MutedCell,
  PrimaryCell,
  type DataViewColumn,
  type DataViewFilter,
} from "@/components/shared/data-view"
import { useRecordPath } from "@/features/subscriptions"
import { useLocalizedPath, useMessages } from "@/i18n"

import { useFormatBytes } from "../lib/use-format-bytes"
import { databasesMessages } from "../messages"
import type { Database } from "../types"
import { DatabaseActions } from "./database-actions"

type DatabasesTableProps = {
  query: UseQueryResult<Database[]>
  /** Adds a column linking to each database's subscription (admin overview). */
  showSubscription?: boolean
  /** Primary button of the "nothing yet" state. */
  emptyAction?: ReactNode
  /** Distinct URL key prefix when the list shares a page with other lists. */
  urlPrefix?: string
}

export function DatabasesTable({
  query,
  showSubscription = false,
  emptyAction,
  urlPrefix,
}: DatabasesTableProps) {
  const t = useMessages(databasesMessages)
  const formatBytes = useFormatBytes()
  const localize = useLocalizedPath()
  const recordPath = useRecordPath()

  const columns: DataViewColumn<Database>[] = [
    {
      id: "name",
      header: t.columns.name,
      width: "minmax(12rem,2fr)",
      hideable: false,
      cell: (db) => (
        <PrimaryCell
          icon={DatabaseIcon}
          title={db.name}
          subtitle={showSubscription ? db.domain : t.engines[db.engine]}
        />
      ),
      sortValue: (db) => db.name,
    },
    ...(showSubscription
      ? [
          {
            id: "subscription",
            header: t.columns.subscription,
            hideBelow: "md" as const,
            cell: (db: Database) => (
              <Link
                to={localize(recordPath(db.subscription_id))}
                className="rounded-xs outline-none hover:underline kbd:focus-visible:ring-2 kbd:focus-visible:ring-ring/40"
              >
                {db.domain}
              </Link>
            ),
            sortValue: (db: Database) => db.domain,
          },
        ]
      : []),
    {
      id: "engine",
      header: t.columns.engine,
      width: "max-content",
      hideBelow: "sm",
      cell: (db) => <MutedCell mono>{t.engines[db.engine]}</MutedCell>,
      sortValue: (db) => db.engine,
    },
    {
      id: "user",
      header: t.columns.user,
      width: "max-content",
      hideBelow: "lg",
      cell: (db) => <MutedCell mono>{db.user}</MutedCell>,
      sortValue: (db) => db.user,
    },
    {
      id: "size",
      header: t.columns.size,
      width: "max-content",
      align: "right",
      hideBelow: "md",
      cell: (db) => (
        <MutedCell className="tabular-nums">
          {db.size_bytes === null ? t.sizeUnknown : formatBytes(db.size_bytes)}
        </MutedCell>
      ),
      sortValue: (db) => db.size_bytes,
    },
    {
      id: "created",
      header: t.columns.createdAt,
      width: "max-content",
      align: "right",
      hideBelow: "lg",
      cell: (db) => <DateCell value={db.created_at} />,
      sortValue: (db) => db.created_at,
    },
  ]

  const filters: DataViewFilter<Database>[] = [
    {
      id: "engine",
      label: t.columns.engine,
      pinned: true,
      options: (["mysql", "postgres"] as const).map((value) => ({
        value,
        label: t.engines[value],
      })),
      value: (db) => db.engine,
    },
  ]

  return (
    <DataView
      id={showSubscription ? "databases-all" : "subscription-databases"}
      urlPrefix={urlPrefix}
      query={query}
      columns={columns}
      filters={filters}
      getRowId={(db) => db.id}
      rowLabel={(db) => db.name}
      search={(db) => `${db.name} ${db.user} ${db.domain}`}
      searchPlaceholder={t.search}
      defaultSort={{ id: "name", desc: false }}
      pageSize={0}
      empty={{
        icon: <DatabaseIcon />,
        title: t.emptyHero.title,
        description: t.emptyHero.description,
        action: emptyAction,
      }}
      rowActions={(db) => <DatabaseActions database={db} />}
    />
  )
}
