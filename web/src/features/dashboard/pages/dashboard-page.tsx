import { PlusIcon } from "lucide-react"
import { useState } from "react"
import { Link } from "react-router"

import { DashboardBackdrop } from "@/components/shared/dashboard-tile"
import { Page } from "@/components/shared/page"
import { Button } from "@/components/ui/button"
import { RecentActivity } from "@/features/activity"
import { AttentionList } from "@/features/attention"
import { useIsAdmin } from "@/features/auth"
import { useRecordListPath } from "@/features/panel-view"
import { useLocalizedPath, useMessages } from "@/i18n"

import { GetStartedView } from "../components/get-started-view"
import { SetupChecklistTile } from "../components/setup-checklist-tile"
import { ServerHealthCard } from "../components/server-health-card"
import { SubscriptionsTile } from "../components/subscriptions-tile"
import { useOverview } from "../hooks/use-dashboard"
import { dashboardMessages } from "../messages"

/** Set when the admin leaves "Get started" for the dashboard on a server without subscriptions. */
const SKIP_KEY = "metrial.overview.skipGetStarted"

function readSkip(): boolean {
  try {
    return localStorage.getItem(SKIP_KEY) === "1"
  } catch {
    return false
  }
}

/**
 * Overview: the "Get started" view on a fresh server. Otherwise open problems first (when there
 * are any), then the server's capacity next to what it hosts, then the latest actions.
 */
export function DashboardPage() {
  const t = useMessages(dashboardMessages)
  const localize = useLocalizedPath()
  const listPath = useRecordListPath()
  const overview = useOverview()
  // Setting up a server ("Get started") is for full admins.
  const isAdmin = useIsAdmin()
  const [skipped, setSkipped] = useState(readSkip)
  const fresh = isAdmin && overview.data?.subscriptions.total === 0

  function setSkip(next: boolean) {
    try {
      if (next) localStorage.setItem(SKIP_KEY, "1")
      else localStorage.removeItem(SKIP_KEY)
    } catch {
      // Private mode: the choice lasts for this visit only.
    }
    setSkipped(next)
  }

  if (overview.data && fresh && !skipped) {
    return (
      <GetStartedView overview={overview.data} onSkip={() => setSkip(true)} />
    )
  }

  const problems = (overview.data?.attention.length ?? 0) > 0
  const attention = (
    <AttentionList
      items={overview.data?.attention}
      query={overview}
      pageSize={5}
    />
  )

  return (
    <Page
      title={t.title}
      description={t.pageDescription}
      actions={
        <>
          {fresh ? (
            <Button variant="outline" onClick={() => setSkip(false)}>
              {t.home.backToStart}
            </Button>
          ) : null}
          <Button asChild>
            <Link to={localize(`${listPath}?new=1`)}>
              <PlusIcon aria-hidden />
              {t.newSubscription}
            </Link>
          </Button>
        </>
      }
    >
      {problems ? attention : null}
      <DashboardBackdrop>
        <div className="grid grid-cols-1 gap-2 @4xl/main:grid-cols-2">
          <ServerHealthCard />
          <SubscriptionsTile overview={overview.data} />
        </div>
        <SetupChecklistTile />
      </DashboardBackdrop>
      {problems ? null : attention}
      <RecentActivity
        title={t.activity.title}
        actions={
          <Button asChild variant="outline">
            <Link to={localize("/activity")}>{t.activity.viewAll}</Link>
          </Button>
        }
      />
    </Page>
  )
}
