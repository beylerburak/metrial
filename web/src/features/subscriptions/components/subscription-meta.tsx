import { UserRoundIcon } from "lucide-react"
import { Link } from "react-router"

import { Badge } from "@/components/ui/badge"
import { useIsOperator } from "@/features/auth"
import { useLocalizedPath, useMessages } from "@/i18n"

import { subscriptionsMessages } from "../messages"
import { SubscriptionTags } from "./subscription-tags"
import type { Subscription } from "../types"

/**
 * Line under the subscription title: customer link (a "Platform" chip when the platform owns
 * it), plan chip, system user (muted, small).
 */
export function SubscriptionMeta({
  subscription: s,
}: {
  subscription: Subscription
}) {
  const messages = useMessages(subscriptionsMessages)
  const t = messages.detail.summary
  const isOperator = useIsOperator()
  const localize = useLocalizedPath()
  const customer = (
    <>
      <UserRoundIcon strokeWidth={1.5} className="size-4 shrink-0" />
      {s.customer_name}
    </>
  )

  return (
    <span className="inline-flex flex-wrap items-center gap-x-2.5 gap-y-1 align-middle">
      {s.customer_id === null ? (
        <Badge variant="outline" size="sm" title={messages.platformHint}>
          {messages.platform}
        </Badge>
      ) : isOperator ? (
        <Link
          to={localize(`/customers/${s.customer_id}`)}
          className="inline-flex items-center gap-1.5 text-foreground underline-offset-2 hover:underline"
        >
          {customer}
        </Link>
      ) : (
        <span className="inline-flex items-center gap-1.5 text-foreground">
          {customer}
        </span>
      )}
      <Badge variant="outline" size="sm" title={t.plan}>
        {s.plan_name}
      </Badge>
      <span className="text-[13px] text-subtle tabular-nums" title={t.sysUser}>
        {s.sys_user}
      </span>
      <SubscriptionTags subscription={s} />
    </span>
  )
}
