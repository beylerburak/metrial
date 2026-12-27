import { Navigate, useLocation, useParams } from "react-router"

import { ActivityPage } from "@/features/activity"
import { useIsAdmin } from "@/features/auth"
import { useLocalizedPath } from "@/i18n"

/** Sends an old top-level URL to its new place, keeping the language, query and hash. */
export function Redirect({ to }: { to: string }) {
  const localize = useLocalizedPath()
  const { search, hash } = useLocation()
  return <Navigate to={`${localize(to)}${search}${hash}`} replace />
}

/** Projects were called subscriptions: bookmarks and links in old e-mails keep working. */
export function OldProjectRoute() {
  const rest = useParams()["*"]
  return <Redirect to={rest ? `/projects/${rest}` : "/projects"} />
}

/**
 * Staff and customers have the action log as a page of its own; an admin's lives in Tools &
 * Settings.
 */
export function ActivityRoute() {
  const isAdmin = useIsAdmin()
  return isAdmin ? <Redirect to="/settings/activity" /> : <ActivityPage />
}
