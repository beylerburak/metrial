import type { ReactNode } from "react"
import { Navigate, useLocation, useParams } from "react-router"

import { ActivityPage } from "@/features/activity"
import { useIsAdmin, useIsOperator } from "@/features/auth"
import { RECORD_PATHS } from "@/features/panel-view"
import { termOfRecord, useSubscription } from "@/features/subscriptions"
import { stripLocale, useLocalizedPath, type RecordTerm } from "@/i18n"

/** Sends an old top-level URL to its new place, keeping the language, query and hash. */
export function Redirect({ to }: { to: string }) {
  const localize = useLocalizedPath()
  const { search, hash } = useLocation()
  return <Navigate to={`${localize(to)}${search}${hash}`} replace />
}

/**
 * A record's pages under `/projects` or `/subscriptions`. At the other one's address (an old
 * bookmark, or a project just given to a customer) it moves to its own, keeping the page, the tab
 * and the hash. An unknown record stays where it is and shows its 404.
 */
export function RecordRoute({
  term,
  children,
}: {
  term: RecordTerm
  children: ReactNode
}) {
  const id = Number(useParams().id) || 0
  const isOperator = useIsOperator()
  const record = useSubscription(id).data
  const { pathname } = useLocation()
  const actual = !isOperator
    ? "subscription"
    : record
      ? termOfRecord(record)
      : term

  if (actual === term) return children
  const rest = stripLocale(pathname).slice(RECORD_PATHS[term].length)
  return <Redirect to={`${RECORD_PATHS[actual]}${rest}`} />
}

/** `/projects` is the operators' own; a customer's list is their subscriptions. */
export function OwnRoute({ children }: { children: ReactNode }) {
  return useIsOperator() ? (
    children
  ) : (
    <Redirect to={RECORD_PATHS.subscription} />
  )
}

/**
 * Staff and customers have the action log as a page of its own; an admin's lives in Tools &
 * Settings.
 */
export function ActivityRoute() {
  const isAdmin = useIsAdmin()
  return isAdmin ? <Redirect to="/settings/activity" /> : <ActivityPage />
}
