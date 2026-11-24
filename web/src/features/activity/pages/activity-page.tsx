import { Page } from "@/components/shared/page"
import { useIsOperator } from "@/features/auth"
import { useMessages } from "@/i18n"

import { useActivityFilters } from "../components/activity-filters"
import { ActivityTable } from "../components/activity-table"
import { activityMessages } from "../messages"

export function ActivityPage() {
  const t = useMessages(activityMessages)
  const isOperator = useIsOperator()
  const filters = useActivityFilters()

  return (
    <Page
      title={isOperator ? t.adminTitle : t.title}
      description={isOperator ? t.pageDescription : t.customerPageDescription}
    >
      <ActivityTable filters={filters} empty={t.empty} />
    </Page>
  )
}
