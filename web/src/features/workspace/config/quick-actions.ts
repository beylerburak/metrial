import type { LucideIcon } from "lucide-react"
import {
  BookOpenIcon,
  KeyRoundIcon,
  LayoutGridIcon,
  UserRoundIcon,
} from "lucide-react"

import type { Role } from "@/features/auth"

export type QuickActionKey =
  "newSubscription" | "newCustomer" | "newPlan" | "newToken"

export type QuickAction = {
  /** Roles that may use it (staff cannot create plans or tokens). */
  roles: Role[]
  key: QuickActionKey
  /** List page that opens its create panel for `?new=1`. */
  path: string
  icon: LucideIcon
}

export const quickActions: QuickAction[] = [
  {
    key: "newSubscription",
    path: "/subscriptions?new=1",
    icon: LayoutGridIcon,
    roles: ["admin", "staff"],
  },
  {
    key: "newCustomer",
    path: "/customers?new=1",
    icon: UserRoundIcon,
    roles: ["admin", "staff"],
  },
  {
    key: "newPlan",
    path: "/plans?new=1",
    icon: BookOpenIcon,
    roles: ["admin"],
  },
  {
    key: "newToken",
    path: "/settings/tokens?new=1",
    icon: KeyRoundIcon,
    roles: ["admin"],
  },
]
