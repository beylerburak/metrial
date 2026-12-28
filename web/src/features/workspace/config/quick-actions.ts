import type { LucideIcon } from "lucide-react"
import {
  BookOpenIcon,
  KeyRoundIcon,
  LayoutGridIcon,
  UserRoundIcon,
} from "lucide-react"

import type { Role } from "@/features/auth"
import type { PanelView } from "@/features/panel-view"

export type QuickActionKey =
  "newProject" | "newSubscription" | "newCustomer" | "newPlan" | "newToken"

export type QuickAction = {
  /** Roles that may use it (staff cannot create plans or tokens). */
  roles: Role[]
  key: QuickActionKey
  /** List page that opens its create panel for `?new=1`. */
  path: string
  icon: LucideIcon
  /** The view that has the action; both when omitted. */
  view?: PanelView
}

export const quickActions: QuickAction[] = [
  {
    key: "newProject",
    path: "/projects?new=1",
    icon: LayoutGridIcon,
    view: "own",
    roles: ["admin", "staff"],
  },
  {
    key: "newSubscription",
    path: "/subscriptions?new=1",
    icon: LayoutGridIcon,
    view: "customers",
    roles: ["admin", "staff"],
  },
  {
    key: "newCustomer",
    path: "/customers?new=1",
    icon: UserRoundIcon,
    view: "customers",
    roles: ["admin", "staff"],
  },
  {
    key: "newPlan",
    path: "/plans?new=1",
    icon: BookOpenIcon,
    view: "customers",
    roles: ["admin"],
  },
  {
    key: "newToken",
    path: "/settings/tokens?new=1",
    icon: KeyRoundIcon,
    roles: ["admin"],
  },
]
