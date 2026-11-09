import { Page } from "@/components/shared/page"
import { useMessages } from "@/i18n"

import { CreatePlanDialog } from "../components/create-plan-dialog"
import { PlansTable } from "../components/plans-table"
import { usePlans } from "../hooks/use-plans"
import { plansMessages } from "../messages"

export function PlansPage() {
  const query = usePlans()
  const t = useMessages(plansMessages)

  return (
    <Page
      title={t.title}
      description={t.pageDescription}
      actions={<CreatePlanDialog />}
    >
      <PlansTable query={query} />
    </Page>
  )
}
