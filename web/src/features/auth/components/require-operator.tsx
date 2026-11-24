import { Navigate, Outlet } from "react-router"

import { useLocalizedPath } from "@/i18n"

import { useRole } from "../hooks/use-role"

/** Routes for admins and staff (overview, customers, plans): a customer lands on their subscriptions. */
export function RequireOperator() {
  const role = useRole()
  const localize = useLocalizedPath()

  if (role === "customer") {
    return <Navigate to={localize("/subscriptions")} replace />
  }

  return <Outlet />
}
