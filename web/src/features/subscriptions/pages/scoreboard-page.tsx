import { XIcon } from "lucide-react"
import { useMemo } from "react"
import { useSearchParams } from "react-router"

import { Page } from "@/components/shared/page"
import { SectionHeader } from "@/components/shared/section-card"
import { Button } from "@/components/ui/button"
import { RecentDeployments } from "@/features/git-deploy"
import { usePanelView } from "@/features/panel-view"
import { useMessages } from "@/i18n"

import { CreateOwnProject } from "../components/create-own-project"
import { countStandings, Scoreboard } from "../components/scoreboard"
import { SubscriptionsTable } from "../components/subscriptions-table"
import { useSubscriptions } from "../hooks/use-subscriptions"
import { standing, STANDINGS, type Standing } from "../lib/project-state"
import { subscriptionsMessages } from "../messages"

const PARAM = "standing"

/**
 * The home of the own view: where the projects stand, the projects themselves and what was
 * deployed last across them. The server's own overview stays a page of its own.
 */
export function ScoreboardPage() {
  const all = useSubscriptions()
  const t = useMessages(subscriptionsMessages)
  const { scoreboard: s } = t
  const { setView } = usePanelView()
  const [search, setSearch] = useSearchParams()

  const own = useMemo(
    () => all.data?.filter((project) => project.customer_id === null),
    [all.data]
  )
  const others = (all.data?.length ?? 0) - (own?.length ?? 0)

  // A tile that emptied meanwhile no longer filters.
  const asked = STANDINGS.find((key) => key === search.get(PARAM)) ?? null
  const selected = asked && own && countStandings(own)[asked] > 0 ? asked : null
  const rows = selected ? own?.filter((p) => standing(p) === selected) : own

  function select(next: Standing | null) {
    setSearch(
      (current) => {
        const params = new URLSearchParams(current)
        if (next) params.set(PARAM, next)
        else params.delete(PARAM)
        return params
      },
      { replace: true }
    )
  }

  return (
    <Page
      title={s.title}
      description={s.description}
      actions={<CreateOwnProject />}
    >
      {own && own.length > 0 ? (
        <Scoreboard projects={own} selected={selected} onSelect={select} />
      ) : null}
      <section className="flex min-w-0 flex-col gap-3">
        <SectionHeader
          title={s.lineup}
          actions={
            selected ? (
              <Button variant="outline" size="sm" onClick={() => select(null)}>
                {s.standings[selected]}
                <XIcon aria-hidden />
                <span className="sr-only">{s.showAll}</span>
              </Button>
            ) : null
          }
        />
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
      </section>
      {own?.some((p) => p.git_url !== null) ? (
        <RecentDeployments
          own
          title={s.latest}
          description={s.latestDescription}
        />
      ) : null}
    </Page>
  )
}
