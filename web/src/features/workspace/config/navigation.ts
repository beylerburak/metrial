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
import type { PanelView } from "@/features/panel-view"

import type { QuickActionKey } from "./quick-actions"

export type NavKey =
  | "projectSummary"
  | "projects"
  | "overview"
  | "subscriptions"
  | "customers"
  | "plans"
  | "settings"
  | "logs"
  | "activity"

/**
 * Where a run of items goes: `main` at the top, `projects` is drawn as the records themselves
 * (`ProjectNav`: own projects, or a customer's subscriptions), `footer` stays at the bottom however long the list of projects gets.
 */
export type NavPlace = "main" | "projects" | "footer"

export type NavItem = {
  key: NavKey
  /** App path without locale prefix. */
  path: string
  icon: LucideIcon
  /** Active on its own page only, not on the pages below it. */
  exact?: boolean
  /**
   * Quick action whose create panel the row's hover `+` opens (the list page opens it for
   * `?new=1`). Only admins and staff see the `+`.
   */
  create?: QuickActionKey
  /** The item leaves the app (opens in a new tab); the row shows an arrow on hover. */
  external?: boolean
  /**
   * Roles that see the item; everyone when omitted. Foreign routes redirect (customers to their
   * subscriptions, staff to the overview).
   */
  roles?: Role[]
  /** The view that has the item; both when omitted. */
  view?: PanelView
}

export type NavSection = { place: NavPlace; items: NavItem[] }

/** Route handle that ties a page to its nav entry (used for the document title). */
export type PageHandle = { navKey: NavKey }

const OPERATORS: Role[] = ["admin", "staff"]

/**
 * The sidebar holds the few places an admin goes every day (docs/ui.md, "Information
 * architecture"): everything about one site lives on its project or subscription, everything
 * server-wide behind Tools & Settings. The own view has the projects themselves in it, a customer
 * their subscriptions; the manage view
 * has a page for each kind of record instead.
 */
export const navigation: NavSection[] = [
  {
    place: "main",
    items: [
      {
        key: "projectSummary",
        path: "/projects",
        icon: LayoutGridIcon,
        exact: true,
        view: "own",
        roles: OPERATORS,
      },
      { key: "overview", path: "/", icon: HouseIcon, roles: OPERATORS },
      {
        key: "subscriptions",
        path: "/subscriptions",
        icon: LayoutGridIcon,
        create: "newSubscription",
        view: "customers",
        roles: OPERATORS,
      },
      {
        key: "customers",
        path: "/customers",
        icon: UserRoundIcon,
        create: "newCustomer",
        view: "customers",
        roles: OPERATORS,
      },
      {
        key: "plans",
        path: "/plans",
        icon: BookOpenIcon,
        create: "newPlan",
        view: "customers",
        roles: OPERATORS,
      },
    ],
  },
  {
    place: "projects",
    items: [
      {
        key: "projects",
        path: "/projects",
        icon: LayoutGridIcon,
        view: "own",
        roles: OPERATORS,
      },
      {
        key: "subscriptions",
        path: "/subscriptions",
        icon: LayoutGridIcon,
        roles: ["customer"],
      },
    ],
  },
  {
    place: "footer",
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
      {
        key: "settings",
        path: "/settings",
        icon: SettingsIcon,
        roles: ["admin"],
      },
    ],
  },
]

/**
 * The navigation a role gets in a view: no foreign pages and no empty groups. An admin's action log lives
 * under Tools & Settings; staff, who have no settings, and customers get it as a page of its own.
 * Staff get the log search the same way (an admin finds it under Tools & Settings).
 */
export function navigationFor(
  role: Role | undefined,
  view: PanelView
): NavSection[] {
  return navigation
    .map((section) => ({
      ...section,
      items: section.items.filter(
        (item) =>
          (!item.roles || (role !== undefined && item.roles.includes(role))) &&
          (!item.view || item.view === view)
      ),
    }))
    .filter((section) => section.items.length > 0)
}

export function mainNavigationFor(
  role: Role | undefined,
  view: PanelView
): NavItem[] {
  return (
    navigationFor(role, view)
      .flatMap((section) => section.items)
      // The same page as the project summary.
      .filter((item) => item.key !== "projects")
  )
}
