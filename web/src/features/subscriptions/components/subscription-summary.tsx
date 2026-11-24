import { PencilIcon } from "lucide-react"
import { Link } from "react-router"

import { MetadataSection } from "@/components/shared/metadata-grid"
import { inlineLinkClass } from "@/components/shared/page"
import { Button } from "@/components/ui/button"
import { useIsOperator } from "@/features/auth"
import { useLocalizedPath, useMessages } from "@/i18n"
import { useFormatters } from "@/lib/use-formatters"

import { subscriptionsMessages } from "../messages"
import type { SubscriptionDetail } from "../types"

/**
 * Read-only facts of the subscription as a key/value grid with one Edit action (admins) that
 * opens the edit peek (customer, plan, term).
 */
export function SubscriptionSummary({
  subscription: s,
  onEdit,
  onOpenTab,
}: {
  subscription: SubscriptionDetail
  onEdit: () => void
  onOpenTab: (tab: string) => void
}) {
  const t = useMessages(subscriptionsMessages)
  const { summary } = t.detail
  const { formatDate, formatDay } = useFormatters()
  const localize = useLocalizedPath()
  const isOperator = useIsOperator()

  return (
    <MetadataSection
      title={summary.title}
      actions={
        isOperator ? (
          <Button variant="outline" onClick={onEdit}>
            <PencilIcon strokeWidth={1.5} />
            {t.detail.edit}
          </Button>
        ) : undefined
      }
      items={[
        {
          label: summary.customer,
          value:
            s.customer_id === null ? (
              <span title={t.platformHint}>{t.platform}</span>
            ) : isOperator ? (
              <Link
                to={localize(`/customers/${s.customer_id}`)}
                className={inlineLinkClass}
              >
                {s.customer_name}
              </Link>
            ) : (
              s.customer_name
            ),
        },
        {
          label: summary.plan,
          value: isOperator ? (
            <Link to={localize("/plans")} className={inlineLinkClass}>
              {s.plan_name}
            </Link>
          ) : (
            s.plan_name
          ),
        },
        {
          label: summary.term,
          value: (
            <span className="tabular-nums">
              {formatDay(s.starts_at)} –{" "}
              {s.ends_at ? (
                formatDay(s.ends_at)
              ) : (
                <span title={summary.noEndHint}>{t.noEnd}</span>
              )}
            </span>
          ),
        },
        {
          label: summary.php,
          value: (
            <button
              type="button"
              className={inlineLinkClass}
              onClick={() => onOpenTab("php")}
            >
              {s.php_enabled ? summary.phpOn(s.php_version) : summary.phpOff}
            </button>
          ),
        },
        {
          label: summary.sysUser,
          value: <span className="tabular-nums">{s.sys_user}</span>,
        },
        { label: summary.opened, value: formatDate(s.created_at) },
      ]}
    />
  )
}
