import { useEffect, useSyncExternalStore } from "react"
import { useLocation } from "react-router"

import { useCurrentUser, useIsOperator } from "@/features/auth"
import { useCustomers } from "@/features/customers"
import { stripLocale, type RecordTerm } from "@/i18n"

import { readView, subscribe, writeView, type PanelView } from "./store"

export type { PanelView } from "./store"

/** The view a page belongs to; null for the pages both views share. */
export function viewOfPath(pathname: string): PanelView | null {
  const page = stripLocale(pathname).split("/")[1]
  if (page === "projects") return "own"
  return ["subscriptions", "customers", "plans"].includes(page)
    ? "customers"
    : null
}

/** What the records of a view are called: own projects, or customers' subscriptions. */
export function termOfView(view: PanelView): RecordTerm {
  return view === "own" ? "project" : "subscription"
}

/**
 * Which view of the panel is open. Until the user picks one, a panel with customers opens on
 * them and one without opens on the own projects. A page that belongs to one view always shows
 * that view, also when reached by a link. Customer logins have no views: they get the customers'
 * wording and addresses.
 */
export function usePanelView(): {
  view: PanelView
  /** False while the default is still unknown (the first visit in this browser). */
  isReady: boolean
  setView: (view: PanelView) => void
} {
  const isOperator = useIsOperator()
  const userId = useCurrentUser().id
  const { pathname } = useLocation()
  const customers = useCustomers({ enabled: isOperator })
  const choice = useSyncExternalStore(subscribe, () =>
    readView("choice", userId)
  )
  // The last default, so a reload does not start on the other view while the list loads.
  const remembered = useSyncExternalStore(subscribe, () =>
    readView("default", userId)
  )
  const counted: PanelView | null = customers.data
    ? customers.data.length > 0
      ? "customers"
      : "own"
    : null

  useEffect(() => {
    if (isOperator && counted && counted !== remembered) {
      writeView("default", userId, counted)
    }
  }, [isOperator, counted, remembered, userId])

  const stored = viewOfPath(pathname) ?? choice ?? counted ?? remembered
  return {
    view: isOperator ? (stored ?? "customers") : "customers",
    isReady: !isOperator || stored !== null || customers.isError,
    setView: (view) => writeView("choice", userId, view),
  }
}
