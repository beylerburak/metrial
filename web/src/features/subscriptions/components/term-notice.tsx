import { CalendarClockIcon, CalendarXIcon } from "lucide-react"

import { Callout } from "@/components/shared/callout"
import { useMessages } from "@/i18n"
import { useFormatters } from "@/lib/use-formatters"

import { displayStatus, expiringInDays } from "../lib/status"
import { subscriptionsMessages } from "../messages"
import type { Subscription } from "../types"

/** Callout on the detail page while the term is about to end or has ended. */
export function TermNotice({
  subscription,
  action,
}: {
  subscription: Subscription
  /** "Extend term" button (admins). */
  action?: React.ReactNode
}) {
  const t = useMessages(subscriptionsMessages)
  const { formatDay } = useFormatters()
  const end = subscription.ends_at
  if (!end) return null

  if (displayStatus(subscription) === "expired") {
    return (
      <Callout
        variant="warning"
        icon={CalendarXIcon}
        lead={t.filter.expired}
        action={action}
      >
        {t.detail.expiredNotice(formatDay(end))}
      </Callout>
    )
  }
  const left = expiringInDays(subscription)
  if (left === null) return null
  return (
    <Callout
      variant="caution"
      icon={CalendarClockIcon}
      lead={t.endsIn(left)}
      action={action}
    >
      {t.detail.expiringNotice(formatDay(end), t.endsIn(left))}
    </Callout>
  )
}
