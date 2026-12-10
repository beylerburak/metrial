import type { LucideIcon } from "lucide-react"
import {
  BookOpenIcon,
  HistoryIcon,
  HouseIcon,
  LayoutGridIcon,
  ScrollTextIcon,
  SettingsIcon,
  UserRoundIcon,
} from "lucide-react"

import type { Role } from "@/features/auth"

import type { QuickActionKey } from "./quick-actions"

export type NavKey =
  | "overview"
  | "subscriptions"
  | "customers"
  | "plans"
  | "settings"
  | "logs"
  | "activity"

export type NavGroupKey = "hosting" | "server"

export type NavItem = {
  key: NavKey
  /** App path without locale prefix. */
  path: string
  icon: LucideIcon
  /**
   * Quick action whose create panel the row's hover `+` opens (the list page opens it for
   * `?new=1`). Only admins and staff see the `+`.
   */
  create?: QuickActionKey
  /** The item leaves the app (opens in a new tab); the row shows an arrow on hover. */
  external?: boolean
  /**
   * Roles that see the item; everyone when omitted. Foreign routes redirect (customers to the
   * subscriptions list, staff to the overview).
   */
  roles?: Role[]
}

/** A run of nav items; with a `group` it gets a small title above it. */
export type NavSection = { group?: NavGroupKey; items: NavItem[] }

/** Route handle that ties a page to its nav entry (used for the document title). */
export type PageHandle = { navKey: NavKey }

const OPERATORS: Role[] = ["admin", "staff"]

/**
 * The sidebar holds only the few places an admin goes every day (docs/ui.md, "Information
 * architecture"): everything about one site lives on its subscription, everything server-wide
 * behind Tools & Settings.
 */
export const navigation: NavSection[] = [
  {
    items: [{ key: "overview", path: "/", icon: HouseIcon, roles: OPERATORS }],
  },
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
        roles: OPERATORS,
      },
      {
        key: "plans",
        path: "/plans",
        icon: BookOpenIcon,
        create: "newPlan",
        roles: OPERATORS,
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
        roles: ["admin"],
      },
    ],
  },
  {
    items: [
      {
        key: "logs",
        path: "/settings/logs",
        icon: ScrollTextIcon,
        roles: ["staff"],
      },
      {
        key: "activity",
        path: "/activity",
        icon: HistoryIcon,
        roles: ["staff", "customer"],
      },
    ],
  },
]

/**
 * The navigation a role gets: no foreign pages and no empty groups. An admin's action log lives
 * under Tools & Settings; staff, who have no settings, and customers get it as a page of its own.
 * Staff get the log search the same way (an admin finds it under Tools & Settings).
 */
export function navigationFor(role: Role | undefined): NavSection[] {
  return navigation
    .map((section) => ({
      ...section,
      items: section.items.filter(
        (item) =>
          !item.roles || (role !== undefined && item.roles.includes(role))
      ),
    }))
    .filter((section) => section.items.length > 0)
}

export function mainNavigationFor(role: Role | undefined): NavItem[] {
  return navigationFor(role).flatMap((section) => section.items)
}
