import { useLocation, useNavigate } from "react-router"

import { localizePath, stripLocale, type Locale } from "@/i18n"

/** Navigates to the same page in another locale. */
export function useSwitchLocale() {
  const navigate = useNavigate()
  const { pathname, search } = useLocation()

  return (locale: Locale) =>
    navigate(`${localizePath(stripLocale(pathname), locale)}${search}`)
}
