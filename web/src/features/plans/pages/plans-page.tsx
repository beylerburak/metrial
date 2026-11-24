import { Page } from "@/components/shared/page"
import { useIsAdmin } from "@/features/auth"
import { useMessages } from "@/i18n"

import { CreatePlanDialog } from "../components/create-plan-dialog"
import { PlansTable } from "../components/plans-table"
import { usePlans } from "../hooks/use-plans"
import { plansMessages } from "../messages"

export function PlansPage() {
  const query = usePlans()
  const t = useMessages(plansMessages)
  // Staff read the plans; only full admins change them.
  const isAdmin = useIsAdmin()

  return (
    <Page
      title={t.title}
      description={t.pageDescription}
      actions={isAdmin ? <CreatePlanDialog /> : null}
    >
      <PlansTable query={query} readOnly={!isAdmin} />
    </Page>
  )
}
