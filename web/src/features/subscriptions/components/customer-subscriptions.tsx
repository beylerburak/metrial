import { ChevronRightIcon, GlobeIcon } from "lucide-react"
import { Link } from "react-router"

import { SectionHeader } from "@/components/shared/section-card"
import { Badge } from "@/components/ui/badge"
import { DiskUsageMeter } from "@/features/files"
import { useLocalizedPath, useMessages } from "@/i18n"
import { useFormatters } from "@/lib/use-formatters"
import { projectName } from "@/lib/project-name"

import { expiringInDays } from "../lib/status"
import { subscriptionsMessages } from "../messages"
import type { Subscription } from "../types"
import { CreateSubscriptionDialog } from "./create-subscription-dialog"
import { SubscriptionStatusBadge } from "./subscription-status-badge"

/**
 * A customer's subscriptions (a handful at most) as compact cards: domain, status, plan, end
 * date and disk usage, each opening the subscription; "New subscription" preselects the customer.
 */
export function CustomerSubscriptions({
  customerId,
  subscriptions,
}: {
  customerId: number
  subscriptions: Subscription[]
}) {
  const t = useMessages(subscriptionsMessages)
  const c = t.forCustomer

  return (
    <section className="flex min-w-0 flex-col gap-3">
      <SectionHeader
        title={
          <span className="inline-flex items-center gap-2">
            {c.title}
            {subscriptions.length > 0 ? (
              <span className="inline-flex h-5 items-center rounded-full bg-gray-alpha-100 px-1.5 text-2xs font-medium text-secondary tabular-nums">
                {subscriptions.length}
              </span>
            ) : null}
          </span>
        }
        actions={
          <CreateSubscriptionDialog
            customerId={customerId}
            triggerLabel={c.add}
          />
        }
      />
      {subscriptions.length === 0 ? (
        <p className="rounded-xl border border-dashed border-gray-alpha-200 px-4 py-6 text-center text-sm text-secondary">
          {c.empty}
        </p>
      ) : (
        <ul className="m-0 grid list-none grid-cols-1 gap-3 p-0 md:grid-cols-2 lg:grid-cols-3">
          {subscriptions.map((s) => (
            <li key={s.id} className="min-w-0">
              <SubscriptionCard subscription={s} />
            </li>
          ))}
        </ul>
      )}
    </section>
  )
}

function SubscriptionCard({ subscription: s }: { subscription: Subscription }) {
  const t = useMessages(subscriptionsMessages)
  const localize = useLocalizedPath()
  const { formatDay } = useFormatters()
  const left = expiringInDays(s)

  return (
    <Link
      to={localize(`/subscriptions/${s.id}`)}
      className="group flex h-full flex-col gap-3 rounded-xl border border-gray-alpha-150 p-4 focus-ring transition-colors hover:border-gray-alpha-200 hover:bg-gray-alpha-50"
    >
      <div className="flex min-w-0 items-center gap-2">
        <GlobeIcon
          strokeWidth={1.5}
          className="size-4 shrink-0 text-secondary"
        />
        <span className="min-w-0 flex-1 truncate text-sm font-medium text-foreground">
          {projectName(s)}
        </span>
        <ChevronRightIcon
          strokeWidth={1.5}
          className="size-4 shrink-0 text-subtle transition-transform group-hover:translate-x-0.5"
        />
      </div>
      <div className="flex flex-wrap items-center gap-1.5">
        <SubscriptionStatusBadge subscription={s} />
        {s.plan_name ? <Badge variant="outline">{s.plan_name}</Badge> : null}
      </div>
      <div className="mt-auto flex flex-col gap-1.5 text-[13px] leading-[18px] text-secondary">
        <span className="tabular-nums">
          {s.ends_at
            ? t.forCustomer.ends(formatDay(s.ends_at))
            : t.forCustomer.noEnd}
          {left !== null ? (
            <span className="text-error"> · {t.endsIn(left)}</span>
          ) : null}
        </span>
        <DiskUsageMeter subscriptionId={s.id} />
      </div>
    </Link>
  )
}
