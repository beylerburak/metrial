import { Navigate, Outlet, useLocation } from "react-router"

import { FullPageSpinner } from "@/components/shared/full-page-spinner"
import { useLocalizedPath } from "@/i18n"

import { useSession } from "../hooks/use-session"

export function RequireAuth() {
  const session = useSession()
  const location = useLocation()
  const localize = useLocalizedPath()

  if (session.isPending) {
    return <FullPageSpinner />
  }

  if (!session.data) {
    return (
      <Navigate
        to={localize("/login")}
        replace
        state={{ from: location.pathname }}
      />
    )
  }

  return <Outlet />
}
