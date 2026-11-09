import { UserRoundCheckIcon, UserRoundIcon } from "lucide-react"
import { Link } from "react-router"

import { Callout } from "@/components/shared/callout"
import { Button } from "@/components/ui/button"
import { CreateCustomerDialog, useCustomers } from "@/features/customers"
import { CreateSubscriptionDialog } from "@/features/subscriptions"
import { useLocalizedPath, useMessages } from "@/i18n"

import { useSyncCounts } from "../hooks/use-sync-counts"
import { setupMessages } from "../messages"
import type { SetupStatus } from "../types"

/** Optional first customer and subscription, through the customers/subscriptions side peeks. */
export function CustomerStep({
  step,
  plans,
}: {
  step: SetupStatus["customer"]
  plans: number
}) {
  const t = useMessages(setupMessages).customer
  const localize = useLocalizedPath()
  const customers = useCustomers()
  useSyncCounts(customers.data?.length, step.customers)

  return (
    <>
      <Callout
        icon={step.customers > 0 ? UserRoundCheckIcon : UserRoundIcon}
        lead={
          step.customers > 0
            ? t.existing(step.customers, step.subscriptions)
            : t.none
        }
        action={
          step.customers > 0 ? (
            <Button variant="outline" size="sm" asChild>
              <Link to={localize("/customers")}>{t.openCustomers}</Link>
            </Button>
          ) : undefined
        }
      />
      <div className="flex flex-col gap-2">
        <div className="flex flex-wrap gap-2">
          <CreateCustomerDialog />
          <CreateSubscriptionDialog
            trigger={
              <Button variant="outline" disabled={plans === 0}>
                {t.addSubscription}
              </Button>
            }
          />
        </div>
        {plans === 0 ? (
          <p className="text-sm text-secondary">{t.needPlan}</p>
        ) : null}
      </div>
    </>
  )
}
