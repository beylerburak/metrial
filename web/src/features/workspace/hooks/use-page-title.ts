import { useMatches } from "react-router"

import { useMessages } from "@/i18n"

import { navigation, type NavItem, type PageHandle } from "../config/navigation"
import { workspaceMessages } from "../messages"

/** The nav item the current route belongs to (route handle `navKey`). */
export function useCurrentNavItem(): NavItem | undefined {
  const matches = useMatches()
  for (let i = matches.length - 1; i >= 0; i--) {
    const navKey = (matches[i].handle as PageHandle | undefined)?.navKey
    if (navKey) {
      return navigation
        .flatMap((section) => section.items)
        .find((item) => item.key === navKey)
    }
  }
  return undefined
}

export function usePageTitle(): string | undefined {
  const { nav } = useMessages(workspaceMessages)
  const item = useCurrentNavItem()
  return item ? nav[item.key] : undefined
}
