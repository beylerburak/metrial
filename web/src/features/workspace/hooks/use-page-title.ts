import { useLocation, useMatches } from "react-router"

import { useIsOperator, useRole } from "@/features/auth"
import { usePanelView } from "@/features/panel-view"
import { stripLocale, useMessages } from "@/i18n"

import { navigation, type NavItem, type PageHandle } from "../config/navigation"
import { workspaceMessages } from "../messages"

/**
 * The nav item the current route belongs to (route handle `navKey`). A page under `/settings` that
 * only another role has in its sidebar (Logs: staff) belongs to Tools & Settings. The projects list
 * is the project summary in the own view; a project's page still belongs to Projects.
 */
export function useCurrentNavItem(): NavItem | undefined {
  const matches = useMatches()
  const role = useRole()
  const isOperator = useIsOperator()
  const { view } = usePanelView()
  const path = stripLocale(useLocation().pathname)
  for (let i = matches.length - 1; i >= 0; i--) {
    const navKey = (matches[i].handle as PageHandle | undefined)?.navKey
    if (navKey) {
      const items = navigation.flatMap((section) => section.items)
      if (navKey === "subscriptions" && isOperator && view === "own") {
        const home = items.find((entry) => entry.key === "projectSummary")
        if (home?.path === path) return home
      }
      const item = items.find((entry) => entry.key === navKey)
      const hidden = role && item?.roles && !item.roles.includes(role)
      return hidden && item.path.startsWith("/settings/")
        ? items.find((entry) => entry.key === "settings")
        : item
    }
  }
  return undefined
}

export function usePageTitle(): string | undefined {
  const { nav } = useMessages(workspaceMessages)
  const item = useCurrentNavItem()
  return item ? nav[item.key] : undefined
}
