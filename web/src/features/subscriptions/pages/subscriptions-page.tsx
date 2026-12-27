import { useMemo } from "react"

import { Page } from "@/components/shared/page"
import { Button } from "@/components/ui/button"
import { useIsOperator } from "@/features/auth"
import { usePanelView } from "@/features/panel-view"
import { useMessages } from "@/i18n"

import { CreateOwnProject } from "../components/create-own-project"
import { CreateSubscriptionDialog } from "../components/create-subscription-dialog"
import { SubscriptionsTable } from "../components/subscriptions-table"
import { useSubscriptions } from "../hooks/use-subscriptions"
import { subscriptionsMessages } from "../messages"

/** The projects list: the own ones only, or all of them in the customers view. */
export function SubscriptionsPage() {
  const t = useMessages(subscriptionsMessages)
  const isOperator = useIsOperator()
  const { view } = usePanelView()

  if (isOperator && view === "own") return <OwnProjects />
  return <AllProjects isOperator={isOperator} description={t.pageDescription} />
}

function AllProjects({
  isOperator,
  description,
}: {
  isOperator: boolean
  description: string
}) {
  const query = useSubscriptions()
  const t = useMessages(subscriptionsMessages)

  return (
    <Page
      title={t.title}
      description={description}
      actions={isOperator ? <CreateSubscriptionDialog /> : null}
    >
      <SubscriptionsTable query={query} hideCustomer={!isOperator} />
    </Page>
  )
}

function OwnProjects() {
  const all = useSubscriptions()
  const t = useMessages(subscriptionsMessages)
  const { setView } = usePanelView()
  const rows = useMemo(
    () => all.data?.filter((project) => project.customer_id === null),
    [all.data]
  )
  const others = (all.data?.length ?? 0) - (rows?.length ?? 0)

  return (
    <Page
      title={t.title}
      description={t.own.pageDescription}
      actions={<CreateOwnProject />}
    >
      <SubscriptionsTable query={{ ...all, data: rows } as typeof all} own />
      {/* What this view leaves out is always named, so nothing looks lost. */}
      {others > 0 ? (
        <p className="flex flex-wrap items-center gap-x-2 gap-y-1 text-sm text-secondary">
          {t.own.others(others)}
          <Button
            variant="outline"
            size="sm"
            onClick={() => setView("customers")}
          >
            {t.own.showOthers}
          </Button>
        </p>
      ) : null}
    </Page>
  )
}
