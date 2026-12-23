import { SearchXIcon } from "lucide-react"
import {
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react"

import { EmptyState } from "@/components/shared/empty-state"
import { QueryError } from "@/components/shared/query-error"
import { Button } from "@/components/ui/button"
import { useLocale, useMessages } from "@/i18n"
import { cn } from "@/lib/utils"

import { applyView, filterOptions } from "./filtering"
import { DataViewFilterChip } from "./filter-controls"
import { DataViewGrid, GridSkeleton, type RowGroup } from "./grid"
import { dataViewMessages } from "./messages"
import {
  CustomizeColumns,
  DataViewSearch,
  FiltersMenu,
  GroupByMenu,
} from "./toolbar"
import type {
  DataViewColumn,
  DataViewFilter,
  DataViewGrouping,
  EmptyConfig,
  Sort,
} from "./types"
import { BREAKPOINTS } from "./types"
import { useColumnPrefs, useDataViewState } from "./use-data-view-state"

export type DataViewServerMode = {
  /** Rows matching the current search/filters on the server (for "Showing x of y"). */
  total?: number
  hasMore?: boolean
  onLoadMore?: () => void
  loadingMore?: boolean
}

/** The parts of a react-query result DataView reads (a `useQuery` result fits as is). */
export type DataViewQuery<T> = {
  isPending: boolean
  isError: boolean
  error: unknown
  data: T[] | undefined
  isFetching: boolean
  refetch: () => unknown
}

export type DataViewProps<T> = {
  /** Stable id of the view: keys the saved column layout. */
  id: string
  /** The rows, or a `query` whose data are the rows (adds loading and error states). */
  rows?: T[]
  query?: DataViewQuery<T>
  columns: DataViewColumn<T>[]
  getRowId: (row: T) => string | number
  /** Whole row links here (detail page). */
  rowHref?: (row: T) => string | undefined
  /** Whole row runs this (side peek) when there is no `rowHref`. */
  onRowClick?: (row: T) => void
  /** Accessible name of the row link/button, e.g. the domain. */
  rowLabel?: (row: T) => string
  /** Right-aligned actions: `RowQuickAction`s (hover only) and a `RowActionsMenu` (always). */
  rowActions?: (row: T) => ReactNode
  /** Text the search box looks in; omit to hide the search box. */
  search?: (row: T) => string
  searchPlaceholder?: string
  filters?: DataViewFilter<T>[]
  /** "Group by" options; the choice lives in the URL (`group=<id>`). */
  groupings?: DataViewGrouping<T>[]
  /** Grouping applied until the user picks another (or "No grouping"). */
  defaultGrouping?: string
  defaultSort?: Sort
  /** Prefix of the URL keys when a page shows more than one list (`mb` → `mb.q`). */
  urlPrefix?: string
  /** "Nothing here yet" state, shown when there are no rows at all. */
  empty: EmptyConfig
  /** Enables row checkboxes; renders the bulk actions for the selected rows. */
  bulkActions?: (selected: T[], clear: () => void) => ReactNode
  /** Rows that can't be selected show no checkbox (e.g. already imported). */
  canSelect?: (row: T) => boolean
  /** Rows per page before "Load more" (client mode). 0 shows everything. Default 50. */
  pageSize?: number
  /** Rows are already searched/filtered/sorted by the server (read the state with `useDataViewState`). */
  server?: DataViewServerMode
  /** `false` hides search, filters and "Customize table" (short embedded lists). */
  toolbar?: boolean
  /**
   * Up to this many rows (before search/filters), search, filter chips, "Filters" and
   * "Customize table" stay hidden: filtering three rows is pointless. They come back as soon as
   * there are more rows, or when a search/filter is active (e.g. from the URL). Default 3; 0
   * always shows them.
   */
  smallListThreshold?: number
  /** Extra controls at the right end of the chips row. */
  toolbarExtra?: ReactNode
  className?: string
}

function useWidth() {
  const ref = useRef<HTMLDivElement>(null)
  const [width, setWidth] = useState(1200)
  useLayoutEffect(() => {
    const node = ref.current
    if (!node) return
    setWidth(node.clientWidth)
    const observer = new ResizeObserver(([entry]) =>
      setWidth(entry.contentRect.width)
    )
    observer.observe(node)
    return () => observer.disconnect()
  }, [])
  return [ref, width] as const
}

/**
 * The one list component (docs/ui.md, "DataView"): a grid table with a sticky
 * toolbar (search, filter chips, "Filters", "Customize table"), two-line primary cells, whole-row
 * links, hover row actions, optional selection, skeleton/error/empty states and "Load more".
 * Search, sort and filters live in the URL; column layout in localStorage.
 */
export function DataView<T>(props: DataViewProps<T>) {
  const { query, rows } = props
  if (query && query.isPending) {
    return <DataViewLoading columns={props.columns} />
  }
  if (query && query.isError && !query.data) {
    return (
      <QueryError
        error={query.error}
        onRetry={() => void query.refetch()}
        retrying={query.isFetching}
      />
    )
  }
  return <DataViewBody {...props} rows={rows ?? query?.data ?? []} />
}

function DataViewLoading<T>({ columns }: { columns: DataViewColumn<T>[] }) {
  return <GridSkeleton columns={columns.filter((c) => !c.defaultHidden)} />
}

function DataViewBody<T>({
  id,
  rows: allRows,
  columns,
  getRowId,
  rowHref,
  onRowClick,
  rowLabel,
  rowActions,
  search,
  searchPlaceholder,
  filters = [],
  groupings = [],
  defaultGrouping,
  defaultSort,
  urlPrefix,
  empty,
  bulkActions,
  canSelect,
  pageSize = 50,
  server,
  toolbar = true,
  smallListThreshold = 3,
  toolbarExtra,
  className,
}: DataViewProps<T> & { rows: T[] }) {
  const t = useMessages(dataViewMessages)
  const locale = useLocale()
  const [ref, width] = useWidth()
  const state = useDataViewState({
    prefix: urlPrefix,
    filterIds: filters.map((f) => f.id),
    defaultSort,
  })
  const prefs = useColumnPrefs(id, {
    order: columns.map((c) => c.id),
    hidden: columns.filter((c) => c.defaultHidden).map((c) => c.id),
  })
  const rawGroup = state.group
  const [added, setAdded] = useState<string[]>([])
  const [selected, setSelected] = useState<Set<string | number>>(new Set())
  const [limit, setLimit] = useState({ key: "", count: pageSize })

  const filtering =
    state.query.trim() !== "" ||
    Object.values(state.filters).some((v) => v.length > 0)

  const visibleRows = useMemo(
    () =>
      server
        ? allRows
        : applyView({
            rows: allRows,
            query: state.query,
            searchText: search,
            filters,
            values: state.filters,
            sort: state.sort,
            columns,
            locale,
          }),
    [
      allRows,
      server,
      state.query,
      search,
      filters,
      state.filters,
      state.sort,
      columns,
      locale,
    ]
  )

  // "Load more" starts over when the search or filters change.
  const viewKey = JSON.stringify([state.query, state.filters, state.sort])
  const count = limit.key === viewKey ? limit.count : pageSize
  const paged =
    server || pageSize === 0 ? visibleRows : visibleRows.slice(0, count)

  const groupingId = rawGroup === null ? (defaultGrouping ?? null) : rawGroup
  const grouping = groupings.find((g) => g.id === groupingId)
  const groups = useMemo(
    () => (grouping ? groupRows(paged, grouping) : undefined),
    [paged, grouping]
  )

  const byId = new Map(columns.map((c) => [c.id, c]))
  const shownColumns = prefs.order
    .map((cid) => byId.get(cid))
    .filter((c): c is DataViewColumn<T> => Boolean(c))
    .filter(
      (c) =>
        (c.hideable === false || !prefs.hidden.includes(c.id)) &&
        (!c.hideBelow || width >= BREAKPOINTS[c.hideBelow])
    )

  const selectable = Boolean(bulkActions)
  const selectableRows = canSelect ? visibleRows.filter(canSelect) : visibleRows
  const rowIds = new Set(selectableRows.map(getRowId))
  const selectedRows = selectable
    ? selectableRows.filter((r) => selected.has(getRowId(r)))
    : []
  const clearSelection = () => setSelected(new Set())

  const chipFilters = filters.filter(
    (f) =>
      f.pinned || added.includes(f.id) || (state.filters[f.id]?.length ?? 0) > 0
  )
  const menuFilters = filters.filter((f) => !chipFilters.includes(f))
  const hideableColumns = columns.filter((c) => c.hideable !== false)
  const noData = allRows.length === 0 && !filtering
  const smallList =
    !filtering &&
    !(server?.hasMore ?? false) &&
    (server?.total ?? allRows.length) <= smallListThreshold
  const viewControls =
    toolbar &&
    !noData &&
    !smallList &&
    Boolean(
      search ||
      filters.length > 0 ||
      groupings.length > 0 ||
      hideableColumns.length > 1
    )
  // Selection and page extras still need the toolbar row on a small list.
  const showToolbar =
    viewControls ||
    (toolbar && !noData && (selectedRows.length > 0 || Boolean(toolbarExtra)))

  return (
    <div ref={ref} className={cn("flex min-w-0 flex-col", className)}>
      {showToolbar ? (
        <div className="sticky top-(--header-height) z-10 -mt-2 bg-background pt-2">
          {viewControls && search ? (
            <DataViewSearch
              value={state.query}
              onChange={state.setQuery}
              placeholder={searchPlaceholder}
            />
          ) : null}
          <div className="my-2 flex items-start gap-1">
            {selectedRows.length > 0 ? (
              <div className="flex min-h-6 flex-1 flex-wrap items-center gap-2">
                <span className="text-xs font-medium text-foreground tabular-nums">
                  {t.selected(selectedRows.length)}
                </span>
                {bulkActions?.(selectedRows, clearSelection)}
                <button
                  type="button"
                  onClick={clearSelection}
                  className="text-xs font-medium text-secondary focus-ring hover:text-foreground"
                >
                  {t.clearSelection}
                </button>
              </div>
            ) : !viewControls ? (
              <div className="flex-1" />
            ) : (
              <div className="-my-1 no-scrollbar flex min-w-0 flex-1 items-center gap-1 overflow-x-auto py-1 sm:flex-wrap">
                {chipFilters.map((filter) => (
                  <DataViewFilterChip
                    key={filter.id}
                    filter={filter}
                    options={filterOptions(filter, allRows)}
                    selected={state.filters[filter.id] ?? []}
                    onChange={(values) => {
                      state.setFilter(filter.id, values)
                      if (!values.length && !filter.pinned) {
                        setAdded((a) => a.filter((x) => x !== filter.id))
                      }
                    }}
                  />
                ))}
                {menuFilters.length > 0 ? (
                  <FiltersMenu
                    filters={menuFilters}
                    onAdd={(fid) => setAdded((a) => [...a, fid])}
                  />
                ) : null}
              </div>
            )}
            <div className="ml-auto flex shrink-0 items-center gap-1">
              {toolbarExtra}
              {viewControls && groupings.length > 0 ? (
                <GroupByMenu
                  options={groupings}
                  value={grouping?.id ?? null}
                  onChange={(id) => state.setGroup(id ?? "")}
                />
              ) : null}
              {viewControls && hideableColumns.length > 1 ? (
                <CustomizeColumns
                  columns={columns.map((c) => ({
                    id: c.id,
                    header: c.header,
                    hideable: c.hideable !== false,
                  }))}
                  order={prefs.order}
                  hidden={prefs.hidden}
                  customized={prefs.customized}
                  onOrder={prefs.setOrder}
                  onHidden={prefs.setHidden}
                  onReset={prefs.reset}
                />
              ) : null}
            </div>
          </div>
        </div>
      ) : null}

      {noData ? (
        <EmptyState
          icon={empty.icon}
          title={empty.title}
          description={empty.description}
          action={empty.action}
        />
      ) : visibleRows.length === 0 ? (
        <EmptyState
          icon={SearchXIcon}
          title={t.noResults}
          description={t.noResultsHint}
          action={
            <Button
              variant="outline"
              size="sm"
              onClick={() => {
                state.clearAll()
                setAdded([])
              }}
            >
              {t.clearFilters}
            </Button>
          }
        />
      ) : (
        <DataViewGrid
          rows={paged}
          groups={groups}
          columns={shownColumns}
          getRowId={getRowId}
          rowHref={rowHref}
          onRowClick={onRowClick}
          rowLabel={rowLabel}
          rowActions={rowActions}
          sort={state.sort}
          onSort={toolbar ? state.setSort : undefined}
          selection={
            selectable
              ? {
                  selected,
                  allSelected:
                    selectableRows.length > 0 &&
                    selectableRows.every((r) => selected.has(getRowId(r))),
                  canSelect,
                  toggle: (rid) =>
                    setSelected((current) => {
                      const next = new Set(
                        [...current].filter((x) => rowIds.has(x))
                      )
                      if (next.has(rid)) next.delete(rid)
                      else next.add(rid)
                      return next
                    }),
                  toggleAll: (on) =>
                    setSelected(
                      on ? new Set(selectableRows.map(getRowId)) : new Set()
                    ),
                }
              : undefined
          }
        />
      )}

      {visibleRows.length > 0 ? (
        <LoadMore
          shown={server ? allRows.length : paged.length}
          total={server ? server.total : visibleRows.length}
          hasMore={
            server ? Boolean(server.hasMore) : paged.length < visibleRows.length
          }
          loading={server?.loadingMore}
          onMore={
            server
              ? server.onLoadMore
              : () => setLimit({ key: viewKey, count: count + pageSize })
          }
        />
      ) : null}
    </div>
  )
}

function LoadMore({
  shown,
  total,
  hasMore,
  loading,
  onMore,
}: {
  shown: number
  /** Unknown in server mode without a count: then only the button shows. */
  total?: number
  hasMore: boolean
  loading?: boolean
  onMore?: () => void
}) {
  const t = useMessages(dataViewMessages)
  if (!hasMore) return null
  return (
    <div className="flex flex-col items-center gap-2 pb-2">
      {total !== undefined ? (
        <span className="text-xs text-secondary tabular-nums">
          {t.showing(shown, total)}
        </span>
      ) : null}
      <Button variant="outline" size="sm" loading={loading} onClick={onMore}>
        {t.loadMore}
      </Button>
    </div>
  )
}

/** Buckets rows by the grouping; the "none" bucket goes last, the others by label. */
function groupRows<T>(rows: T[], grouping: DataViewGrouping<T>): RowGroup<T>[] {
  const buckets = new Map<string, RowGroup<T>>()
  const none: RowGroup<T> = { key: "", label: grouping.noneLabel, rows: [] }
  for (const row of rows) {
    const keys = grouping.value(row)
    if (keys.length === 0) {
      none.rows.push(row)
      continue
    }
    for (const { key, label } of keys) {
      const bucket = buckets.get(key) ?? { key, label, rows: [] }
      bucket.rows.push(row)
      buckets.set(key, bucket)
    }
  }
  const named = [...buckets.values()].sort((a, b) =>
    a.label.localeCompare(b.label)
  )
  return none.rows.length > 0 ? [...named, none] : named
}
