import { useEffect } from "react"
import { useLocation, useNavigate } from "react-router"

import { useIsAdmin } from "@/features/auth"
import { stripLocale, useLocalizedPath } from "@/i18n"

import { useSetup } from "../hooks/use-setup"
import { SETUP_PATH } from "../lib/paths"

/** Set once the wizard was offered in this browser session (tab). */
const PROMPTED_KEY = "metrial.setup.prompted"

function promptedThisSession(): boolean {
  try {
    return window.sessionStorage.getItem(PROMPTED_KEY) === "1"
  } catch {
    return false
  }
}

/** Module state: the gate re-renders on every navigation, the answer must stick. */
let prompted = promptedThisSession()

function markPrompted() {
  prompted = true
  try {
    window.sessionStorage.setItem(PROMPTED_KEY, "1")
  } catch {
    // Private mode without storage: the wizard may show once more.
  }
}

/**
 * Opens the setup wizard for an admin landing on Overview (after sign-in) while the server
 * says `show` (neither finished nor postponed), once per browser session. Customers and
 * deep links are left alone; renders nothing.
 */
export function SetupGate() {
  const isAdmin = useIsAdmin()
  const { pathname } = useLocation()
  const navigate = useNavigate()
  const localize = useLocalizedPath()
  const atHome = stripLocale(pathname) === "/"
  const query = useSetup({ enabled: isAdmin && atHome && !prompted })
  const show = query.data?.show

  useEffect(() => {
    if (!isAdmin || show === undefined || prompted || !atHome) return
    markPrompted()
    if (show) navigate(localize(SETUP_PATH), { replace: true })
  }, [isAdmin, show, atHome, navigate, localize])

  return null
}
