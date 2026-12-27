import { useEffect, useSyncExternalStore } from "react"
import { useLocation } from "react-router"

import { useCurrentUser, useIsOperator } from "@/features/auth"
import { useCustomers } from "@/features/customers"
import { stripLocale } from "@/i18n"

import { readView, subscribe, writeView, type PanelView } from "./store"

export type { PanelView } from "./store"

/** Pages that exist only in the customers view. */
export function isCustomersPath(pathname: string): boolean {
  return /^\/(customers|plans)(\/|$)/.test(stripLocale(pathname))
}

/**
 * Which view of the panel is open. Until the user picks one, a panel with customers opens on
 * them and one without opens on the own projects. A customer's or plan's page always shows the
 * customers view, also when reached by a link. Customer logins have no views.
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

  const stored = choice ?? counted ?? remembered
  return {
    view:
      !isOperator || isCustomersPath(pathname)
        ? "customers"
        : (stored ?? "customers"),
    isReady: !isOperator || stored !== null || customers.isError,
    setView: (view) => writeView("choice", userId, view),
  }
}
