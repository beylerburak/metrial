import { useEffect, useMemo, useState } from "react"
import { useLocation } from "react-router"

import { useIsOperator } from "@/features/auth"
import { useSubscriptions } from "@/features/subscriptions"
import { stripLocale, useLocale } from "@/i18n"
import { projectName } from "@/lib/project-name"

/** Rows the sidebar shows at most; the rest is one click away on the list page. */
const MAX_ROWS = 8
const STORAGE_KEY = "metrial.sidebar.projects"

function readOpened(): number[] {
  try {
    const parsed: unknown = JSON.parse(
      localStorage.getItem(STORAGE_KEY) ?? "[]"
    )
    return Array.isArray(parsed)
      ? parsed.filter((id): id is number => typeof id === "number")
      : []
  } catch {
    return []
  }
}

/** The project or subscription whose page is open, from the address. */
export function useOpenProjectId(): number | null {
  const { pathname } = useLocation()
  const match = /^\/(?:projects|subscriptions)\/(\d+)(\/|$)/.exec(
    stripLocale(pathname)
  )
  return match ? Number(match[1]) : null
}

/**
 * The own projects (a customer's subscriptions) for the sidebar. All of them while they fit; otherwise the ones
 * opened last, topped up by name. Always in name order, so a row does not jump when it is clicked.
 */
export function useSidebarProjects() {
  const query = useSubscriptions()
  const isOperator = useIsOperator()
  const locale = useLocale()
  const openId = useOpenProjectId()
  const [opened, setOpened] = useState(readOpened)

  // The open project moves to the front (adjusted while rendering, stored afterwards).
  if (openId !== null && opened[0] !== openId) {
    setOpened([openId, ...opened.filter((id) => id !== openId)].slice(0, 50))
  }
  useEffect(() => {
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(opened))
    } catch {
      // Storage disabled: only the order of preference is lost.
    }
  }, [opened])

  const { projects, hidden } = useMemo(() => {
    const byName = (query.data ?? [])
      .filter((p) => !isOperator || p.customer_id === null)
      .sort((a, b) => projectName(a).localeCompare(projectName(b), locale))
    if (byName.length <= MAX_ROWS) return { projects: byName, hidden: 0 }
    const rank = new Map(opened.map((id, index) => [id, index]))
    const shown = new Set(
      [...byName]
        .sort(
          (a, b) =>
            (rank.get(a.id) ?? opened.length) -
            (rank.get(b.id) ?? opened.length)
        )
        .slice(0, MAX_ROWS)
        .map((p) => p.id)
    )
    return {
      projects: byName.filter((p) => shown.has(p.id)),
      hidden: byName.length - MAX_ROWS,
    }
  }, [query.data, isOperator, locale, opened])

  return { projects, hidden, openId, isPending: query.isPending }
}
