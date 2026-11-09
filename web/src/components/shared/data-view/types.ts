import type { ReactNode } from "react"

export type SortValue = string | number | boolean | null | undefined

export type Sort = { id: string; desc: boolean }

/** Container-width breakpoints (px of the list's own width, not the viewport). */
export const BREAKPOINTS = { sm: 640, md: 768, lg: 1024, xl: 1280 } as const
export type Breakpoint = keyof typeof BREAKPOINTS

export type DataViewColumn<T> = {
  id: string
  header: string
  /** Cell content. Use `PrimaryCell` for the first column, `MutedCell`/`DateCell` for others. */
  cell: (row: T) => ReactNode
  /**
   * Grid track (`grid-template-columns` entry). Default `minmax(0,1fr)`. Use `minmax(0,2fr)` for
   * the primary column, `max-content` for badges and dates, a fixed `8rem` for numbers.
   */
  width?: string
  align?: "left" | "right"
  /** Hidden while the list is narrower than this breakpoint. */
  hideBelow?: Breakpoint
  /** Click-to-sort by this value; empty values always sort last. */
  sortValue?: (row: T) => SortValue
  /** `false` keeps the column out of "Customize table" (the primary column). Default true. */
  hideable?: boolean
  /** Starts hidden; the user can show it from "Customize table". */
  defaultHidden?: boolean
  className?: string
}

export type FilterOption = {
  value: string
  label: string
  /** Optional 16px icon or dot before the label. */
  icon?: ReactNode
}

type FilterBase = {
  id: string
  label: string
  /** Always shown as a chip. Unpinned filters are added from the "Filters" menu. */
  pinned?: boolean
}

/** Multi-select filter: a row matches when one of its values is selected. */
export type SelectFilter<T> = FilterBase & {
  kind?: "select"
  /** Fixed options, or options derived from the rows (e.g. the plans in use). */
  options: FilterOption[] | ((rows: T[]) => FilterOption[])
  /** The row's value(s) for this filter. Ignored in server mode. */
  value?: (row: T) => string | string[] | null | undefined
  /** Single choice (radio) instead of multi-select. */
  single?: boolean
}

/** Date range filter (presets: last 24 hours / 7 / 30 / 90 days, or a custom range). */
export type DateFilter<T> = FilterBase & {
  kind: "date"
  /** ISO timestamp or `YYYY-MM-DD` of the row. Ignored in server mode. */
  value?: (row: T) => string | null | undefined
}

export type DataViewFilter<T> = SelectFilter<T> | DateFilter<T>

/** Filter values as stored in the URL: select → values, date → `7d` or `from..to`. */
export type FilterValues = Record<string, string[]>

export type EmptyConfig = {
  /** A lucide icon element, e.g. `<ServerIcon />`. */
  icon: ReactNode
  title: string
  description?: ReactNode
  /** Usually one primary `Button` that creates the first item. */
  action?: ReactNode
}

/** A way to group the rows under headings ("Group by" in the toolbar). */
export type DataViewGrouping<T> = {
  id: string
  label: string
  /** The groups a row belongs to; several = the row shows in each. Empty = the "none" group. */
  value: (row: T) => { key: string; label: string }[]
  /** Heading of the rows without a group; shown last. */
  noneLabel: string
}
