import { Badge } from "@/components/ui/badge"
import { useMessages } from "@/i18n"

import { displayStatus } from "../lib/status"
import { subscriptionsMessages } from "../messages"
import type { Subscription } from "../types"

export function SubscriptionStatusBadge({
  subscription,
}: {
  subscription: Pick<Subscription, "status" | "suspend_reason">
}) {
  const t = useMessages(subscriptionsMessages)
  const status = displayStatus(subscription)

  return (
    <Badge variant={status === "active" ? "secondary" : "destructive"}>
      {t.status[status]}
    </Badge>
  )
}
