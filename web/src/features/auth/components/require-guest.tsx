import { Navigate, Outlet, useLocation } from "react-router"

import { FullPageSpinner } from "@/components/shared/full-page-spinner"
import { useLocalizedPath } from "@/i18n"

import { useSession } from "../hooks/use-session"

export function RequireGuest() {
  const session = useSession()
  const location = useLocation()
  const localize = useLocalizedPath()

  if (session.isPending) {
    return <FullPageSpinner />
  }

  if (session.data) {
    const from = (location.state as { from?: string } | null)?.from
    return <Navigate to={from ?? localize("/")} replace />
  }

  return <Outlet />
}
