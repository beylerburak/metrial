import { Navigate, Outlet } from "react-router"

import { useLocalizedPath } from "@/i18n"

import { useRole } from "../hooks/use-role"

/**
 * Full-admin routes (server settings, team): a customer lands on their subscriptions, staff on
 * the overview.
 */
export function RequireAdmin() {
  const role = useRole()
  const localize = useLocalizedPath()

  if (role === "customer") {
    return <Navigate to={localize("/subscriptions")} replace />
  }
  if (role === "staff") {
    return <Navigate to={localize("/")} replace />
  }

  return <Outlet />
}
