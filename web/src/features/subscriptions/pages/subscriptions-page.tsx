import { Page } from "@/components/shared/page"
import { useIsOperator } from "@/features/auth"
import { useMessages } from "@/i18n"

import { CreateSubscriptionDialog } from "../components/create-subscription-dialog"
import { SubscriptionsTable } from "../components/subscriptions-table"
import { useSubscriptions } from "../hooks/use-subscriptions"
import { subscriptionsMessages } from "../messages"

export function SubscriptionsPage() {
  const query = useSubscriptions()
  const t = useMessages(subscriptionsMessages)
  const isOperator = useIsOperator()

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
