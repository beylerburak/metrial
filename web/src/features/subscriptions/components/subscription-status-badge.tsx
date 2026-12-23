import {
  CalendarX2Icon,
  CircleCheckIcon,
  CirclePauseIcon,
  type LucideIcon,
} from "lucide-react"

import { Badge } from "@/components/ui/badge"
import { useMessages } from "@/i18n"
import { cn } from "@/lib/utils"

import { displayStatus } from "../lib/status"
import { subscriptionsMessages } from "../messages"
import type { DisplayStatus, Subscription } from "../types"

const STOPPED: Record<
  Exclude<DisplayStatus, "active">,
  { icon: LucideIcon; variant: "warning" | "destructive" }
> = {
  suspended: { icon: CirclePauseIcon, variant: "warning" },
  expired: { icon: CalendarX2Icon, variant: "destructive" },
}

/** Running is quiet text with a check; a stopped subscription gets a coloured badge. */
export function SubscriptionStatusBadge({
  subscription,
  compact,
}: {
  /** Narrow screens show the icon alone; the word stays for screen readers. */
  compact?: boolean
  subscription: Pick<Subscription, "status" | "suspend_reason">
}) {
  const t = useMessages(subscriptionsMessages)
  const status = displayStatus(subscription)

  if (status === "active") {
    return (
      <span className="inline-flex h-6 items-center gap-1.5 text-sm text-secondary">
        <CircleCheckIcon
          aria-hidden
          strokeWidth={1.75}
          className="size-4 text-status-good"
        />
        <span className={cn(compact && "max-sm:sr-only")}>
          {t.status.active}
        </span>
      </span>
    )
  }
  const { icon: Icon, variant } = STOPPED[status]
  return (
    <Badge
      variant={variant}
      className={cn("-ml-1 pl-1.5", compact && "max-sm:px-1.5")}
    >
      <Icon aria-hidden strokeWidth={1.75} className="size-3.5!" />
      <span className={cn(compact && "max-sm:sr-only")}>
        {t.status[status]}
      </span>
    </Badge>
  )
}
