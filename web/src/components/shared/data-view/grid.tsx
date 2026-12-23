import { ArrowDownIcon, ArrowUpIcon } from "lucide-react"
import type { MouseEvent, ReactNode } from "react"
import { Link, useNavigate } from "react-router"

import { Checkbox } from "@/components/ui/checkbox"
import { Skeleton } from "@/components/ui/skeleton"
import { commonMessages, useMessages } from "@/i18n"
import { cn } from "@/lib/utils"

import { dataViewMessages } from "./messages"
import type { DataViewColumn, Sort } from "./types"

type Selection<T> = {
  canSelect?: (row: T) => boolean
  selected: Set<string | number>
  allSelected: boolean
  toggle: (id: string | number) => void
  toggleAll: (on: boolean) => void
}

const SELECT_TRACK = "1.25rem"
const DEFAULT_TRACK = "minmax(0,1fr)"

function template<T>(
  columns: DataViewColumn<T>[],
  selection: boolean,
  actions: boolean
) {
  return [
    ...(selection ? [SELECT_TRACK] : []),
    ...columns.map((c) => c.width ?? DEFAULT_TRACK),
    ...(actions ? ["min-content"] : []),
  ].join(" ")
}

const headerRowClass =
  "col-span-full grid h-9 grid-cols-subgrid items-center border-b px-2.5 py-2"
const headerCellClass =
  "flex min-w-0 items-center gap-1.5 text-sm font-medium whitespace-nowrap text-secondary"
const rowClass =
  "group/row relative col-span-full grid min-h-12 grid-cols-subgrid items-center rounded-lg px-2.5 py-1.5"
const cellClass =
  "relative flex min-w-0 items-center text-sm font-normal whitespace-nowrap text-foreground"

/** Clicks on these inside a row keep their own behaviour instead of opening the row. */
const INTERACTIVE =
  "a, button, input, textarea, select, label, [role=button], [role=menuitem], [role=checkbox], [role=switch], [data-row-ignore]"

export type RowGroup<T> = { key: string; label: string; rows: T[] }

export function DataViewGrid<T>({
  rows,
  groups,
  columns,
  getRowId,
  rowHref,
  onRowClick,
  rowLabel,
  rowActions,
  sort,
  onSort,
  selection,
}: {
  rows: T[]
  /** Rows under group headings (a row can sit in several groups); replaces `rows`. */
  groups?: RowGroup<T>[]
  columns: DataViewColumn<T>[]
  getRowId: (row: T) => string | number
  rowHref?: (row: T) => string | undefined
  onRowClick?: (row: T) => void
  rowLabel?: (row: T) => string
  rowActions?: (row: T) => ReactNode
  sort?: Sort
  onSort?: (sort: Sort | undefined) => void
  selection?: Selection<T>
}) {
  const t = useMessages(dataViewMessages)
  const common = useMessages(commonMessages)
  const navigate = useNavigate()
  const anySelected = Boolean(selection && selection.selected.size > 0)

  function toggleSort(id: string) {
    if (!onSort) return
    if (sort?.id !== id) onSort({ id, desc: false })
    else if (!sort.desc) onSort({ id, desc: true })
    else onSort(undefined)
  }

  function onClick(event: MouseEvent<HTMLDivElement>, row: T) {
    const target = event.target as HTMLElement
    // Portals (menus, dialogs opened from the row) bubble here through React.
    if (
      event.defaultPrevented ||
      !event.currentTarget.contains(target) ||
      target.closest(INTERACTIVE) ||
      window.getSelection()?.toString()
    ) {
      return
    }
    const href = rowHref?.(row)
    if (href) {
      if (event.metaKey || event.ctrlKey) window.open(href, "_blank")
      else void navigate(href)
    } else {
      onRowClick?.(row)
    }
  }

  const renderRow = (row: T, groupKey: string) => {
    const id = getRowId(row)
    const href = rowHref?.(row)
    const clickable = Boolean(href || onRowClick)
    const checked = selection?.selected.has(id) ?? false
    const label = rowLabel?.(row) ?? String(id)
    return (
      <div
        key={`${groupKey}:${id}`}
        role="row"
        onClick={clickable ? (event) => onClick(event, row) : undefined}
        className={cn(rowClass, clickable && "cursor-pointer")}
      >
        {href ? (
          <Link
            to={href}
            aria-label={label}
            className="absolute inset-0 rounded-lg focus-ring group-hover/row:bg-gray-alpha-50 active:bg-gray-alpha-100"
          />
        ) : onRowClick ? (
          <button
            type="button"
            aria-label={label}
            onClick={() => onRowClick(row)}
            className="absolute inset-0 rounded-lg focus-ring group-hover/row:bg-gray-alpha-50 active:bg-gray-alpha-100"
          />
        ) : (
          <span
            aria-hidden
            className="absolute inset-0 rounded-lg group-hover/row:bg-gray-alpha-50"
          />
        )}
        {selection ? (
          <div role="cell" className="relative flex items-center">
            {selection.canSelect && !selection.canSelect(row) ? null : (
              <Checkbox
                checked={checked}
                onCheckedChange={() => selection.toggle(id)}
                aria-label={`${t.selectRow}: ${label}`}
                className={cn(
                  !checked &&
                    !anySelected &&
                    "lg:opacity-0 lg:group-hover/row:opacity-100 lg:focus-visible:opacity-100"
                )}
              />
            )}
          </div>
        ) : null}
        {columns.map((column) => (
          <div
            key={column.id}
            role="cell"
            className={cn(
              cellClass,
              column.align === "right" && "justify-end text-right",
              column.className
            )}
          >
            {column.cell(row)}
          </div>
        ))}
        {rowActions ? (
          <div
            role="cell"
            className="relative -my-1 flex items-center justify-end gap-0.5"
          >
            {rowActions(row)}
          </div>
        ) : null}
      </div>
    )
  }

  return (
    // `relative`: sr-only texts are absolute and would otherwise widen the page from out here.
    <div className="relative overflow-x-auto">
      <div
        role="table"
        className="grid min-w-fit gap-x-4 sm:gap-x-8"
        style={{
          gridTemplateColumns: template(
            columns,
            Boolean(selection),
            Boolean(rowActions)
          ),
        }}
      >
        <div role="row" className={headerRowClass}>
          {selection ? (
            <div role="columnheader" className="flex items-center">
              <Checkbox
                checked={
                  selection.allSelected
                    ? true
                    : anySelected
                      ? "indeterminate"
                      : false
                }
                onCheckedChange={(next) => selection.toggleAll(next === true)}
                aria-label={t.selectAll}
              />
            </div>
          ) : null}
          {columns.map((column) => {
            const active = sort?.id === column.id
            const right = column.align === "right"
            return (
              <div
                key={column.id}
                role="columnheader"
                aria-sort={
                  active ? (sort.desc ? "descending" : "ascending") : undefined
                }
                className={cn(headerCellClass, right && "flex-row-reverse")}
              >
                {column.sortValue && onSort ? (
                  <button
                    type="button"
                    onClick={() => toggleSort(column.id)}
                    aria-label={t.sortBy(column.header)}
                    className={cn(
                      "group/sort inline-flex min-w-0 items-center gap-1.5 rounded-md focus-ring hover:text-foreground",
                      right && "flex-row-reverse"
                    )}
                  >
                    <span className="truncate">{column.header}</span>
                    {active && sort.desc ? (
                      <ArrowDownIcon strokeWidth={1.5} className="size-3.5" />
                    ) : (
                      <ArrowUpIcon
                        strokeWidth={1.5}
                        className={cn(
                          "size-3.5",
                          !active &&
                            "opacity-0 group-hover/sort:opacity-100 group-focus-visible/sort:opacity-100"
                        )}
                      />
                    )}
                  </button>
                ) : (
                  <span className="truncate">{column.header}</span>
                )}
              </div>
            )
          })}
          {rowActions ? (
            <div role="columnheader">
              <span className="sr-only">{common.rowActions}</span>
            </div>
          ) : null}
        </div>

        {groups ? (
          groups.map((group) => (
            <div
              key={group.key}
              role="rowgroup"
              aria-label={group.label}
              className="col-span-full grid grid-cols-subgrid gap-y-px pt-3"
            >
              <div
                role="row"
                className="col-span-full flex items-center gap-2 px-2.5 text-sm font-medium text-secondary"
              >
                <span className="truncate">{group.label}</span>
                <span className="rounded-full bg-gray-alpha-100 px-1.5 text-2xs leading-4 tabular-nums">
                  {group.rows.length}
                </span>
              </div>
              {group.rows.map((row) => renderRow(row, group.key))}
            </div>
          ))
        ) : (
          <div
            role="rowgroup"
            className="col-span-full grid grid-cols-subgrid gap-y-px py-1.5"
          >
            {rows.map((row) => renderRow(row, ""))}
          </div>
        )}
      </div>
    </div>
  )
}

/** Loading placeholder in the grid's shape (header + 5 rows). */
export function GridSkeleton<T>({
  columns,
  rows = 5,
}: {
  columns: DataViewColumn<T>[]
  rows?: number
}) {
  const { loading } = useMessages(commonMessages)
  const shown = columns.slice(0, 5)
  return (
    <div role="status" aria-live="polite" aria-busy="true">
      <span className="sr-only">{loading}</span>
      <div
        aria-hidden
        className="grid gap-x-4 sm:gap-x-8"
        style={{ gridTemplateColumns: template(shown, false, false) }}
      >
        <div className={headerRowClass}>
          {shown.map((c) => (
            <Skeleton key={c.id} className="h-3.5 w-16" />
          ))}
        </div>
        <div className="col-span-full grid grid-cols-subgrid gap-y-px py-1.5">
          {Array.from({ length: rows }, (_, i) => (
            <div key={i} className={rowClass}>
              {shown.map((c, j) =>
                j === 0 ? (
                  <div key={c.id} className="flex flex-col gap-1.5">
                    <Skeleton className="h-3.5 w-40 max-w-full" />
                    <Skeleton className="h-3.5 w-28 max-w-full" />
                  </div>
                ) : (
                  <Skeleton key={c.id} className="h-3.5 w-20 max-w-full" />
                )
              )}
            </div>
          ))}
        </div>
      </div>
    </div>
  )
}
