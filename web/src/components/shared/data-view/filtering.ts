import { fold } from "@/lib/fold"

import type {
  DataViewColumn,
  DataViewFilter,
  FilterOption,
  FilterValues,
  Sort,
  SortValue,
} from "./types"

export const DATE_PRESETS = ["24h", "7d", "30d", "90d"] as const
export type DatePreset = (typeof DATE_PRESETS)[number]

const PRESET_MS: Record<DatePreset, number> = {
  "24h": 24 * 3600_000,
  "7d": 7 * 86400_000,
  "30d": 30 * 86400_000,
  "90d": 90 * 86400_000,
}

/** `[from, to)` in ms for a date filter value (`7d` or `YYYY-MM-DD..YYYY-MM-DD`, ends optional). */
export function dateRange(
  value: string,
  now = Date.now()
): [number, number] | null {
  if (value in PRESET_MS)
    return [now - PRESET_MS[value as DatePreset], Infinity]
  const [from, to] = value.split("..")
  if (from === undefined || to === undefined) return null
  const start = from ? Date.parse(`${from}T00:00:00`) : -Infinity
  // The "to" day is inclusive.
  const end = to ? Date.parse(`${to}T00:00:00`) + 86400_000 : Infinity
  if (Number.isNaN(start) || Number.isNaN(end)) return null
  return [start, end]
}

export function filterOptions<T>(
  filter: DataViewFilter<T>,
  rows: T[]
): FilterOption[] {
  if (filter.kind === "date") return []
  return typeof filter.options === "function"
    ? filter.options(rows)
    : filter.options
}

/** Distinct, sorted options from a row value (for filters like "Plan" or "Customer"). */
export function optionsFrom<T>(
  rows: T[],
  value: (row: T) => string | null | undefined,
  label: (value: string) => string = (v) => v
): FilterOption[] {
  const seen = new Set<string>()
  for (const row of rows) {
    const v = value(row)
    if (v) seen.add(v)
  }
  return [...seen]
    .map((v) => ({ value: v, label: label(v) }))
    .sort((a, b) => a.label.localeCompare(b.label))
}

function matchesFilter<T>(
  row: T,
  filter: DataViewFilter<T>,
  selected: string[]
): boolean {
  if (!filter.value) return true
  if (filter.kind === "date") {
    const range = dateRange(selected[0] ?? "")
    if (!range) return true
    const raw = filter.value(row)
    if (!raw) return false
    const at = Date.parse(raw.length === 10 ? `${raw}T00:00:00` : raw)
    return at >= range[0] && at < range[1]
  }
  const value = filter.value(row)
  const values = Array.isArray(value) ? value : value == null ? [] : [value]
  return values.some((v) => selected.includes(v))
}

function compare(a: SortValue, b: SortValue, locale: string): number {
  const empty = (v: SortValue) => v === null || v === undefined || v === ""
  if (empty(a)) return empty(b) ? 0 : 1
  if (empty(b)) return -1
  if (typeof a === "number" && typeof b === "number") return a - b
  if (typeof a === "boolean" && typeof b === "boolean") return +a - +b
  return String(a).localeCompare(String(b), locale, {
    sensitivity: "base",
    numeric: true,
  })
}

/** Client-side search, filters and sort, in that order. */
export function applyView<T>({
  rows,
  query,
  searchText,
  filters,
  values,
  sort,
  columns,
  locale,
}: {
  rows: T[]
  query: string
  searchText?: (row: T) => string
  filters: DataViewFilter<T>[]
  values: FilterValues
  sort?: Sort
  columns: DataViewColumn<T>[]
  locale: string
}): T[] {
  const needle = fold(query.trim())
  let out = rows
  if (needle && searchText) {
    out = out.filter((row) => fold(searchText(row)).includes(needle))
  }
  for (const filter of filters) {
    const selected = values[filter.id]
    if (selected?.length) {
      out = out.filter((row) => matchesFilter(row, filter, selected))
    }
  }
  const sortValue = sort && columns.find((c) => c.id === sort.id)?.sortValue
  if (sort && sortValue) {
    const sign = sort.desc ? -1 : 1
    out = [...out].sort((a, b) => {
      const va = sortValue(a)
      const vb = sortValue(b)
      const empty = (v: SortValue) => v === null || v === undefined || v === ""
      // Empty values stay last in both directions.
      if (empty(va) || empty(vb)) return compare(va, vb, locale)
      return sign * compare(va, vb, locale)
    })
  }
  return out
}
