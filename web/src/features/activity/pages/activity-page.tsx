import { Page } from "@/components/shared/page"
import { useIsAdmin } from "@/features/auth"
import { useMessages } from "@/i18n"

import { useActivityFilters } from "../components/activity-filters"
import { ActivityTable } from "../components/activity-table"
import { activityMessages } from "../messages"

export function ActivityPage() {
  const t = useMessages(activityMessages)
  const isAdmin = useIsAdmin()
  const filters = useActivityFilters()

  return (
    <Page
      title={isAdmin ? t.adminTitle : t.title}
      description={isAdmin ? t.pageDescription : t.customerPageDescription}
    >
      <ActivityTable filters={filters} empty={t.empty} />
    </Page>
  )
}
