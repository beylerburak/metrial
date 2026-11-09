import { LayoutGridIcon, PackageIcon, UserRoundIcon } from "lucide-react"
import { Link } from "react-router"

import {
  GetStarted,
  Step,
  Steps,
  StatusBar,
} from "@/components/shared/get-started"
import { Button } from "@/components/ui/button"
import { useLocalizedPath, useMessages } from "@/i18n"

import { useServerStatus } from "../hooks/use-dashboard"
import { dashboardMessages } from "../messages"
import type { Overview } from "../types"

/**
 * Overview of a fresh server (no subscriptions yet), a greeting, the three
 * next steps (plan → customer → subscription, ticked when done) and a live server status line.
 */
export function GetStartedView({
  overview,
  onSkip,
}: {
  overview: Overview
  onSkip: () => void
}) {
  const t = useMessages(dashboardMessages)
  const h = t.home
  const localize = useLocalizedPath()
  const status = useServerStatus().data
  const services = status?.services ?? []
  const known = services.some((s) => s.state !== "unknown")
  const running = services.filter((s) => s.state === "active").length

  const hasPlan = overview.plans > 0
  const hasCustomer = overview.customers > 0

  return (
    <GetStarted
      crumb={t.title}
      title={h.title}
      lead={h.lead}
      action={
        <Button variant="outline" onClick={onSkip}>
          {h.skip}
        </Button>
      }
    >
      <Steps>
        <Step
          done={hasPlan}
          title={h.plan.title}
          description={h.plan.description}
          action={
            hasPlan ? undefined : (
              <Button asChild>
                <Link to={localize("/plans?new=1")}>
                  <PackageIcon strokeWidth={1.5} />
                  {h.plan.action}
                </Link>
              </Button>
            )
          }
        />
        <Step
          done={hasCustomer}
          title={h.customer.title}
          description={h.customer.description}
          action={
            hasCustomer ? undefined : (
              <Button variant={hasPlan ? "default" : "outline"} asChild>
                <Link to={localize("/customers?new=1")}>
                  <UserRoundIcon strokeWidth={1.5} />
                  {h.customer.action}
                </Link>
              </Button>
            )
          }
        />
        <Step
          title={h.subscription.title}
          description={h.subscription.description}
          action={
            <Button
              variant={hasPlan && hasCustomer ? "default" : "outline"}
              asChild
            >
              <Link to={localize("/subscriptions?new=1")}>
                <LayoutGridIcon strokeWidth={1.5} />
                {h.subscription.action}
              </Link>
            </Button>
          }
        />
      </Steps>
      <StatusBar
        className="mt-8"
        link={<Link to={localize("/settings/services")}>{h.statusLink}</Link>}
      >
        {known ? h.status(running, services.length) : h.statusUnknown}
      </StatusBar>
    </GetStarted>
  )
}
