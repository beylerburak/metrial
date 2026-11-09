import { Navigate, useLocation } from "react-router"

import { ActivityPage } from "@/features/activity"
import { useIsAdmin } from "@/features/auth"
import { useLocalizedPath } from "@/i18n"

/** Sends an old top-level URL to its new place, keeping the language, query and hash. */
export function Redirect({ to }: { to: string }) {
  const localize = useLocalizedPath()
  const { search, hash } = useLocation()
  return <Navigate to={`${localize(to)}${search}${hash}`} replace />
}

/** Customers keep their own activity page; an admin's action log lives in Tools & Settings. */
export function ActivityRoute() {
  const isAdmin = useIsAdmin()
  return isAdmin ? <Redirect to="/settings/activity" /> : <ActivityPage />
}
