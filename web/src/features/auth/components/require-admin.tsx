import { Navigate, Outlet } from "react-router"

import { useLocalizedPath } from "@/i18n"

import { useRole } from "../hooks/use-role"

/** Admin-only routes: a customer lands on their subscriptions instead. */
export function RequireAdmin() {
  const role = useRole()
  const localize = useLocalizedPath()

  if (role === "customer") {
    return <Navigate to={localize("/subscriptions")} replace />
  }

  return <Outlet />
}
