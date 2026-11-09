import { useCallback, useMemo, useState } from "react"
import { useSearchParams } from "react-router"

import type { FilterValues, Sort } from "./types"

const LIST_SEPARATOR = ","

/**
 * A list's search, sort and filters, kept in the URL so a filtered view can be shared and
 * survives reloads. Keys: `q`, `sort` (`id` or `-id`) and one key per filter id, each prefixed
 * with `<prefix>.` when a page holds more than one list.
 *
 * In server mode the page calls this hook with the same `prefix` to read what to fetch.
 */
export function useDataViewState({
  prefix,
  filterIds,
  defaultSort,
}: {
  prefix?: string
  filterIds: string[]
  defaultSort?: Sort
}) {
  const [params, setParams] = useSearchParams()
  const key = useCallback(
    (name: string) => (prefix ? `${prefix}.${name}` : name),
    [prefix]
  )

  const query = params.get(key("q")) ?? ""

  const rawSort = params.get(key("sort"))
  const sort: Sort | undefined =
    rawSort === null
      ? defaultSort
      : rawSort === ""
        ? undefined
        : rawSort.startsWith("-")
          ? { id: rawSort.slice(1), desc: true }
          : { id: rawSort, desc: false }

  /** Id of the chosen grouping (`group` key); `""` = none picked on purpose, `null` = default. */
  const group = params.get(key("group"))

  const filterKey = filterIds.join("|")
  const filters = useMemo(() => {
    const values: FilterValues = {}
    for (const id of filterKey ? filterKey.split("|") : []) {
      const raw = params.get(key(id))
      if (raw) values[id] = raw.split(LIST_SEPARATOR).filter(Boolean)
    }
    return values
  }, [params, filterKey, key])

  const update = useCallback(
    (patch: Record<string, string | null>) =>
      setParams(
        (current) => {
          const next = new URLSearchParams(current)
          for (const [name, value] of Object.entries(patch)) {
            if (value === null) next.delete(key(name))
            else next.set(key(name), value)
          }
          return next
        },
        { replace: true, preventScrollReset: true }
      ),
    [setParams, key]
  )

  return {
    query,
    sort,
    filters,
    group,
    setGroup: (id: string | null) => update({ group: id }),
    setQuery: (q: string) => update({ q: q || null }),
    setSort: (next: Sort | undefined) =>
      update({
        // "" = explicitly unsorted (differs from the default sort).
        sort: next
          ? `${next.desc ? "-" : ""}${next.id}`
          : defaultSort
            ? ""
            : null,
      }),
    setFilter: (id: string, values: string[]) =>
      update({ [id]: values.length ? values.join(LIST_SEPARATOR) : null }),
    clearAll: () =>
      update(
        Object.fromEntries([["q", null], ...filterIds.map((id) => [id, null])])
      ),
  }
}

type ColumnPrefs = { order: string[]; hidden: string[] }

/** Column order and visibility of a view, per browser (`localStorage`). */
export function useColumnPrefs(viewId: string, defaults: ColumnPrefs) {
  const storageKey = `metrial.dataview.${viewId}.columns`
  const [prefs, setPrefs] = useState<ColumnPrefs | null>(() => {
    try {
      const raw = localStorage.getItem(storageKey)
      return raw ? (JSON.parse(raw) as ColumnPrefs) : null
    } catch {
      return null
    }
  })

  const save = (next: ColumnPrefs | null) => {
    setPrefs(next)
    try {
      if (next) localStorage.setItem(storageKey, JSON.stringify(next))
      else localStorage.removeItem(storageKey)
    } catch {
      // Private mode or full storage: keep the choice for this visit only.
    }
  }

  // Columns added after the prefs were saved go to their default place (the end).
  const current = prefs ?? defaults
  const order = [
    ...current.order.filter((id) => defaults.order.includes(id)),
    ...defaults.order.filter((id) => !current.order.includes(id)),
  ]
  const hidden = prefs
    ? current.hidden.filter((id) => defaults.order.includes(id))
    : defaults.hidden

  return {
    order,
    hidden,
    customized: prefs !== null,
    setOrder: (next: string[]) => save({ order: next, hidden }),
    setHidden: (next: string[]) => save({ order, hidden: next }),
    reset: () => save(null),
  }
}
