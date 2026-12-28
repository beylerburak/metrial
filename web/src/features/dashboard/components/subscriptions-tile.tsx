import type { ReactNode } from "react"
import { Link } from "react-router"

import { DashboardTile } from "@/components/shared/dashboard-tile"
import { TickParts } from "@/components/shared/tick-scale"
import { Skeleton } from "@/components/ui/skeleton"
import { useIsAdmin } from "@/features/auth"
import { usePanelView, useRecordListPath } from "@/features/panel-view"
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
 * What the server hosts: subscriptions by status (one block each, with a legend), then the
 * totals of customers, domains, databases and certificates. "Ending soon" is carved out of
 * active so the parts add up to the total.
 */
export function SubscriptionsTile({
  overview: o,
}: {
  overview: Overview | undefined
}) {
  const t = useMessages(dashboardMessages).tiles
  const localize = useLocalizedPath()
  const listPath = useRecordListPath()
  const locale = INTL_LOCALES[useLocale()]
  const isAdmin = useIsAdmin()
  const { view } = usePanelView()
  const s = o?.subscriptions
  const c = o?.certificates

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
          <TickParts
            segments={parts.map((p) => ({
              key: p.key,
              value: p.value,
              className: p.fill,
            }))}
          />
          <ul className="grid grid-cols-2 gap-x-6 gap-y-3">
            {parts.map((p) => (
              <li key={p.key}>
                <Link
                  to={localize(listPath)}
                  className="flex items-center gap-2 rounded-md text-[13px] focus-ring outline-none hover:text-foreground"
                >
                  <span
                    aria-hidden
                    className={cn("h-3 w-[3px] shrink-0", p.fill)}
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
      {o && c ? (
        <dl className="mt-5 flex flex-col divide-y divide-gray-alpha-150 border-t border-gray-alpha-150">
          {/* The totals are the whole server's; without customers the own view skips the row. */}
          {view === "customers" || o.customers > 0 ? (
            <Total
              label={t.customers}
              value={o.customers.toLocaleString(locale)}
              to={localize("/customers")}
            />
          ) : null}
          <Total
            label={t.domains}
            value={o.domains.toLocaleString(locale)}
            to={localize(listPath)}
          />
          <Total
            label={t.databases}
            value={o.databases.toLocaleString(locale)}
            // The database servers page is for full admins only.
            to={isAdmin ? localize("/settings/database-servers") : undefined}
          />
          <Total
            label={t.certificates}
            value={c.total.toLocaleString(locale)}
            note={
              c.failing > 0 ? (
                <span className="text-error">
                  {t.certificatesFailing(c.failing)}
                </span>
              ) : c.expiring > 0 ? (
                t.certificatesExpiring(c.expiring)
              ) : undefined
            }
            to={localize(listPath)}
          />
        </dl>
      ) : null}
    </DashboardTile>
  )
}

/** One total: label, optional note, value; the whole row links to its list. */
function Total({
  label,
  value,
  note,
  to,
}: {
  label: string
  value: string
  note?: ReactNode
  to?: string
}) {
  return (
    <div className="group relative flex items-center gap-3 py-2.5 text-[13px] last:pb-0">
      <dt className="text-secondary group-hover:text-foreground">
        {to ? (
          <Link
            to={to}
            className="rounded-md focus-ring outline-none after:absolute after:inset-0"
          >
            {label}
          </Link>
        ) : (
          label
        )}
      </dt>
      <dd className="m-0 ml-auto flex items-baseline gap-2.5">
        {note ? <span className="text-secondary">{note}</span> : null}
        <span className="font-medium text-foreground tabular-nums">
          {value}
        </span>
      </dd>
    </div>
  )
}
