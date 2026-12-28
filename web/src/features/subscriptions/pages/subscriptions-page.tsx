import { Page } from "@/components/shared/page"
import { useIsOperator } from "@/features/auth"
import { usePanelView } from "@/features/panel-view"
import { useMessages } from "@/i18n"

import { CreateSubscriptionDialog } from "../components/create-subscription-dialog"
import { SubscriptionsTable } from "../components/subscriptions-table"
import { useSubscriptions } from "../hooks/use-subscriptions"
import { subscriptionsMessages } from "../messages"
import { ProjectSummaryPage } from "./project-summary-page"

/** `/projects`: the summary of the own projects, or the list of all in the manage view. */
export function SubscriptionsPage() {
  const isOperator = useIsOperator()
  const { view } = usePanelView()

  if (isOperator && view === "own") return <ProjectSummaryPage />
  return <AllProjects isOperator={isOperator} />
}

function AllProjects({ isOperator }: { isOperator: boolean }) {
  const query = useSubscriptions()
  const t = useMessages(subscriptionsMessages)

  return (
    <Page
      title={t.title}
      description={t.pageDescription}
      actions={isOperator ? <CreateSubscriptionDialog /> : null}
    >
      <SubscriptionsTable query={query} hideCustomer={!isOperator} />
    </Page>
  )
}
