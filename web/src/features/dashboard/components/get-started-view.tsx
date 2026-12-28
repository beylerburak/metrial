import {
  LayoutGridIcon,
  PackageIcon,
  UserRoundIcon,
  UsersRoundIcon,
} from "lucide-react"
import { Link } from "react-router"

import {
  GetStarted,
  Step,
  Steps,
  StatusBar,
} from "@/components/shared/get-started"
import { Button } from "@/components/ui/button"
import { usePanelView, useRecordListPath } from "@/features/panel-view"
import { useLocalizedPath, useMessages } from "@/i18n"

import { useServerStatus } from "../hooks/use-dashboard"
import { dashboardMessages } from "../messages"
import type { Overview } from "../types"

/**
 * Overview of a fresh server (no projects yet): a greeting, the next steps and a live server status
 * line. The own view needs one step, the first project, and names the way to host customers; the
 * customers view has three (plan → customer → project, ticked when done).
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
  const listPath = useRecordListPath()
  const { view, setView } = usePanelView()
  const own = view === "own"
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
      lead={own ? h.own.lead : h.lead}
      action={
        <Button variant="outline" onClick={onSkip}>
          {h.skip}
        </Button>
      }
    >
      <Steps>
        {own ? null : (
          <>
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
          </>
        )}
        <Step
          title={h.subscription.title}
          description={own ? h.own.description : h.subscription.description}
          action={
            <Button
              variant={own || (hasPlan && hasCustomer) ? "default" : "outline"}
              asChild
            >
              <Link to={localize(`${listPath}?new=1`)}>
                <LayoutGridIcon strokeWidth={1.5} />
                {h.subscription.action}
              </Link>
            </Button>
          }
        />
        {own ? (
          <Step
            title={h.own.customers.title}
            description={h.own.customers.description}
            action={
              <Button variant="outline" onClick={() => setView("customers")}>
                <UsersRoundIcon strokeWidth={1.5} />
                {h.own.customers.action}
              </Button>
            }
          />
        ) : null}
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
