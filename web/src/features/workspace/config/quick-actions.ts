import type { LucideIcon } from "lucide-react"
import {
  BookOpenIcon,
  KeyRoundIcon,
  LayoutGridIcon,
  UserRoundIcon,
} from "lucide-react"

export type QuickActionKey =
  "newSubscription" | "newCustomer" | "newPlan" | "newToken"

export type QuickAction = {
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
  },
  { key: "newCustomer", path: "/customers?new=1", icon: UserRoundIcon },
  { key: "newPlan", path: "/plans?new=1", icon: BookOpenIcon },
  { key: "newToken", path: "/settings/tokens?new=1", icon: KeyRoundIcon },
]
