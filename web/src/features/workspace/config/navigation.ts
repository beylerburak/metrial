import type { LucideIcon } from "lucide-react"
import {
  BookOpenIcon,
  HistoryIcon,
  HouseIcon,
  LayoutGridIcon,
  SettingsIcon,
  UserRoundIcon,
} from "lucide-react"

import type { QuickActionKey } from "./quick-actions"

export type NavKey =
  "overview" | "subscriptions" | "customers" | "plans" | "settings" | "activity"

export type NavGroupKey = "hosting" | "server"

export type NavItem = {
  key: NavKey
  /** App path without locale prefix. */
  path: string
  icon: LucideIcon
  /**
   * Quick action whose create panel the row's hover `+` opens (the list page opens it for
   * `?new=1`). Only admins see the `+`.
   */
  create?: QuickActionKey
  /** The item leaves the app (opens in a new tab); the row shows an arrow on hover. */
  external?: boolean
  /** Hidden for customers; their routes redirect to the subscriptions list. */
  adminOnly?: boolean
  /** Hidden for admins (their action log lives under Tools & Settings). */
  customerOnly?: boolean
}

/** A run of nav items; with a `group` it gets a small title above it. */
export type NavSection = { group?: NavGroupKey; items: NavItem[] }

/** Route handle that ties a page to its nav entry (used for the document title). */
export type PageHandle = { navKey: NavKey }

/**
 * The sidebar holds only the few places an admin goes every day (docs/ui.md, "Information
 * architecture"): everything about one site lives on its subscription, everything server-wide
 * behind Tools & Settings.
 */
export const navigation: NavSection[] = [
  { items: [{ key: "overview", path: "/", icon: HouseIcon, adminOnly: true }] },
  {
    group: "hosting",
    items: [
      {
        key: "subscriptions",
        path: "/subscriptions",
        icon: LayoutGridIcon,
        create: "newSubscription",
      },
      {
        key: "customers",
        path: "/customers",
        icon: UserRoundIcon,
        create: "newCustomer",
        adminOnly: true,
      },
      {
        key: "plans",
        path: "/plans",
        icon: BookOpenIcon,
        create: "newPlan",
        adminOnly: true,
      },
    ],
  },
  {
    group: "server",
    items: [
      {
        key: "settings",
        path: "/settings",
        icon: SettingsIcon,
        adminOnly: true,
      },
    ],
  },
  {
    items: [
      {
        key: "activity",
        path: "/activity",
        icon: HistoryIcon,
        customerOnly: true,
      },
    ],
  },
]

/** The navigation a role gets: no foreign pages and no empty groups. */
export function navigationFor(isAdmin: boolean): NavSection[] {
  return navigation
    .map((section) => ({
      ...section,
      items: section.items.filter((item) =>
        isAdmin ? !item.customerOnly : !item.adminOnly
      ),
    }))
    .filter((section) => section.items.length > 0)
}

export function mainNavigationFor(isAdmin: boolean): NavItem[] {
  return navigationFor(isAdmin).flatMap((section) => section.items)
}
