import { Link } from "react-router"

import { DashboardTile } from "@/components/shared/dashboard-tile"
import { Skeleton } from "@/components/ui/skeleton"
import { INTL_LOCALES, useLocale, useLocalizedPath, useMessages } from "@/i18n"
import { cn } from "@/lib/utils"

import { dashboardMessages } from "../messages"
import type { Overview } from "../types"

type Part = {
  key: "active" | "expiring" | "suspended" | "expired"
  value: number
  /** Bar and legend swatch. */
  fill: string
}

/**
 * Subscriptions by status as one stacked bar with a legend (chart tile). "Ending soon"
 * is carved out of active so the parts add up to the total.
 */
export function SubscriptionsTile({
  overview: o,
}: {
  overview: Overview | undefined
}) {
  const t = useMessages(dashboardMessages).tiles
  const localize = useLocalizedPath()
  const locale = INTL_LOCALES[useLocale()]
  const s = o?.subscriptions

  const parts: Part[] = s
    ? [
        {
          key: "active",
          value: Math.max(0, s.active - s.expiring),
          fill: "bg-foreground",
        },
        { key: "expiring", value: s.expiring, fill: "bg-status-warning" },
        { key: "suspended", value: s.suspended, fill: "bg-gray-alpha-400" },
        { key: "expired", value: s.expired, fill: "bg-status-critical" },
      ]
    : []
  const total = parts.reduce((sum, p) => sum + p.value, 0)

  return (
    <DashboardTile
      title={t.subscriptions}
      value={
        s ? s.total.toLocaleString(locale) : <Skeleton className="h-6 w-10" />
      }
      className="min-w-0"
    >
      {!s ? (
        <Skeleton className="h-3 w-full" />
      ) : total === 0 ? (
        <p className="py-6 text-center text-sm text-secondary">
          {t.noSubscriptions}
        </p>
      ) : (
        <div className="flex flex-col gap-5">
          <div
            className="flex h-3 w-full gap-0.5 overflow-hidden rounded-full"
            aria-hidden
          >
            {parts
              .filter((p) => p.value > 0)
              .map((p) => (
                <div
                  key={p.key}
                  className={cn(
                    "h-full first:rounded-l-full last:rounded-r-full",
                    p.fill
                  )}
                  style={{ width: `${(p.value / total) * 100}%` }}
                />
              ))}
          </div>
          <ul className="grid grid-cols-2 gap-x-6 gap-y-3">
            {parts.map((p) => (
              <li key={p.key}>
                <Link
                  to={localize("/subscriptions")}
                  className="flex items-center gap-2 rounded-md text-[13px] focus-ring outline-none hover:text-foreground"
                >
                  <span
                    aria-hidden
                    className={cn("size-2 shrink-0 rounded-full", p.fill)}
                  />
                  <span className="flex-1 truncate text-secondary">
                    {t.legend[p.key]}
                  </span>
                  <span className="font-medium text-foreground tabular-nums">
                    {p.value.toLocaleString(locale)}
                  </span>
                </Link>
              </li>
            ))}
          </ul>
        </div>
      )}
    </DashboardTile>
  )
}
