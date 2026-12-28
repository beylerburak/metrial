import { CircleCheckIcon, HistoryIcon, OctagonAlertIcon } from "lucide-react"
import { useEffect, useMemo, type ReactNode } from "react"

import {
  DataView,
  DateCell,
  dateRange,
  MutedCell,
  PrimaryCell,
  useDataViewState,
  type DataViewColumn,
  type DataViewFilter,
  type DataViewQuery,
} from "@/components/shared/data-view"
import { useRecordPath } from "@/features/subscriptions"
import { useLocalizedPath, useMessages } from "@/i18n"
import { fold } from "@/lib/fold"

import { useActions } from "../hooks/use-actions"
import { activityMessages } from "../messages"
import type { ActionEntry } from "../types"
import { ActionResultBadge } from "./action-result-badge"
import { useActionLabels } from "./use-action-labels"

type ActivityTableProps = {
  /** Restricts the log to one subscription or customer (embedded lists). */
  scope?: { subscriptionId?: number; customerId?: number }
  /** Only the latest `limit` entries, no paging (short embedded lists). */
  limit?: number
  /** Search, filters and column settings; off for embedded lists. */
  toolbar?: boolean
  /** Filters (page only); subscription, actor and action are sent to the server. */
  filters?: DataViewFilter<ActionEntry>[]
  urlPrefix?: string
  empty: { title: string; description?: ReactNode }
}

/** Many server pages may be fetched to fill a client-side filter (result, time, search). */
const MAX_AUTO_PAGES = 20
const MIN_ROWS = 25

/**
 * The action log as a DataView in server mode: the server filters by subscription, customer,
 * actor and action and pages with a cursor ("Load more"); search, result and time are applied to
 * the rows loaded so far, loading further pages while a filter leaves too few rows.
 */
export function ActivityTable({
  scope,
  limit,
  toolbar = true,
  filters = [],
  urlPrefix,
  empty,
}: ActivityTableProps) {
  const t = useMessages(activityMessages)
  const labels = useActionLabels()
  const localize = useLocalizedPath()
  const recordPath = useRecordPath()
  const state = useDataViewState({
    prefix: urlPrefix,
    filterIds: filters.map((f) => f.id),
  })

  const subscriptionId =
    scope?.subscriptionId ??
    (Number(state.filters.subscription?.[0]) || undefined)
  const query = useActions({
    subscriptionId,
    customerId: scope?.customerId,
    action: state.filters.action?.[0],
    actor: state.filters.actor?.[0],
    limit,
  })

  const loaded = useMemo(
    () => query.data?.pages.flatMap((page) => page.items) ?? [],
    [query.data]
  )
  const searchText = (e: ActionEntry) =>
    [
      labels.action(e),
      e.action,
      labels.target(e) ?? "",
      labels.actor(e),
      e.error ?? "",
    ].join(" ")

  const needle = fold(state.query.trim())
  const results = state.filters.result ?? []
  const dateValue = state.filters.date?.[0]
  const range = dateValue ? dateRange(dateValue) : null
  const clientFiltering = Boolean(needle || results.length || range)
  const rows = (() => {
    const items = limit ? loaded.slice(0, limit) : loaded
    if (!clientFiltering) return items
    return items.filter((e) => {
      if (needle && !fold(searchText(e)).includes(needle)) return false
      if (results.length && !results.includes(e.result)) return false
      if (range) {
        const at = Date.parse(e.at)
        if (at < range[0] || at >= range[1]) return false
      }
      return true
    })
  })()

  const { hasNextPage, isFetchingNextPage, fetchNextPage } = query
  const pages = query.data?.pages.length ?? 0
  useEffect(() => {
    if (
      clientFiltering &&
      rows.length < MIN_ROWS &&
      hasNextPage &&
      !isFetchingNextPage &&
      pages < MAX_AUTO_PAGES
    ) {
      void fetchNextPage()
    }
  }, [
    clientFiltering,
    rows.length,
    hasNextPage,
    isFetchingNextPage,
    pages,
    fetchNextPage,
  ])

  const columns: DataViewColumn<ActionEntry>[] = [
    {
      id: "action",
      header: t.columns.action,
      width: "minmax(12rem,2fr)",
      hideable: false,
      cell: (e) => (
        <PrimaryCell
          icon={e.result === "error" ? OctagonAlertIcon : CircleCheckIcon}
          title={labels.action(e)}
          subtitle={
            e.result === "error" && e.error ? (
              <span className="text-error">{e.error}</span>
            ) : (
              labels.target(e)
            )
          }
        />
      ),
    },
    {
      id: "target",
      header: t.columns.target,
      defaultHidden: true,
      hideBelow: "md",
      cell: (e) => <MutedCell>{labels.target(e) ?? "—"}</MutedCell>,
    },
    {
      id: "result",
      header: t.columns.result,
      width: "max-content",
      // The row icon and the error line already tell a failure apart.
      hideBelow: "sm",
      cell: (e) => <ActionResultBadge result={e.result} />,
    },
    {
      id: "actor",
      header: t.columns.actor,
      width: "minmax(0,1fr)",
      hideBelow: "md",
      cell: (e) => <MutedCell mono>{labels.actor(e)}</MutedCell>,
    },
    {
      id: "time",
      header: t.columns.time,
      width: "max-content",
      align: "right",
      cell: (e) => <DateCell value={e.at} relative />,
    },
  ]

  // The loading/error states of an infinite query, in the shape DataView reads.
  const listQuery: DataViewQuery<ActionEntry> = {
    isPending: query.isPending,
    isError: query.isError,
    error: query.error,
    data: query.isPending ? undefined : rows,
    refetch: query.refetch,
    isFetching: query.isFetching,
  }

  return (
    <DataView
      id={scope ? "activity-embedded" : "activity"}
      urlPrefix={urlPrefix}
      query={listQuery}
      columns={columns}
      filters={filters}
      toolbar={toolbar}
      getRowId={(e) => e.id}
      rowHref={(e) =>
        e.subscription_id !== null && e.action !== "subscription.remove"
          ? localize(recordPath(e.subscription_id))
          : undefined
      }
      rowLabel={(e) => labels.action(e)}
      search={toolbar ? searchText : undefined}
      searchPlaceholder={t.search}
      pageSize={0}
      server={
        limit
          ? undefined
          : {
              hasMore: hasNextPage,
              onLoadMore: () => void fetchNextPage(),
              loadingMore: isFetchingNextPage,
            }
      }
      empty={{ icon: <HistoryIcon />, ...empty }}
    />
  )
}
