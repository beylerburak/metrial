import { useLocation, useMatches } from "react-router"

import { useRole } from "@/features/auth"
import { stripLocale, useMessages } from "@/i18n"

import { navigation, type NavItem, type PageHandle } from "../config/navigation"
import { workspaceMessages } from "../messages"

/**
 * The nav item the current route belongs to (route handle `navKey`). A page under `/settings` that
 * only another role has in its sidebar (Logs: staff) belongs to Tools & Settings. `/projects`
 * itself is the project summary; a project's page belongs to Projects.
 */
export function useCurrentNavItem(): NavItem | undefined {
  const matches = useMatches()
  const role = useRole()
  const path = stripLocale(useLocation().pathname)
  for (let i = matches.length - 1; i >= 0; i--) {
    const navKey = (matches[i].handle as PageHandle | undefined)?.navKey
    if (navKey) {
      const items = navigation.flatMap((section) => section.items)
      if (navKey === "projects") {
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
