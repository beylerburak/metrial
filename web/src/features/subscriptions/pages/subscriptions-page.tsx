import { useMemo } from "react"
import { Link } from "react-router"

import { Page } from "@/components/shared/page"
import { Button } from "@/components/ui/button"
import { useIsOperator } from "@/features/auth"
import { RECORD_PATHS } from "@/features/panel-view"
import { useLocalizedPath, useMessages } from "@/i18n"

import { CreateSubscriptionDialog } from "../components/create-subscription-dialog"
import { SubscriptionsTable } from "../components/subscriptions-table"
import { termOfRecord } from "../hooks/use-record-path"
import { useSubscriptions } from "../hooks/use-subscriptions"
import { subscriptionsMessages } from "../messages"

/**
 * `/subscriptions`: every customer's subscriptions, or a customer's own. The operators' projects
 * have a page of their own (`ProjectSummaryPage`).
 */
export function SubscriptionsPage() {
  const isOperator = useIsOperator()
  const all = useSubscriptions()
  const t = useMessages(subscriptionsMessages)
  const localize = useLocalizedPath()

  const rows = useMemo(
    () =>
      isOperator
        ? all.data?.filter((s) => termOfRecord(s) === "subscription")
        : all.data,
    [all.data, isOperator]
  )
  const own = (all.data?.length ?? 0) - (rows?.length ?? 0)

  return (
    <Page
      title={t.title}
      description={isOperator ? t.pageDescription : t.customerPageDescription}
      actions={isOperator ? <CreateSubscriptionDialog /> : null}
    >
      <SubscriptionsTable
        query={{ ...all, data: rows } as typeof all}
        hideCustomer={!isOperator}
        emptyText={isOperator ? undefined : t.empty.forCustomer}
      />
      {/* What this list leaves out is always named, so nothing looks lost. */}
      {own > 0 ? (
        <p className="flex flex-wrap items-center gap-x-2 gap-y-1 text-sm text-secondary">
          {t.ownProjects.count(own)}
          <Button variant="outline" size="sm" asChild>
            <Link to={localize(RECORD_PATHS.project)}>
              {t.ownProjects.show}
            </Link>
          </Button>
        </p>
      ) : null}
    </Page>
  )
}
