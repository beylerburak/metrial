import type { ReactNode } from "react"

import { DashboardBackdrop } from "@/components/shared/dashboard-tile"
import { Spinner } from "@/components/ui/spinner"
import { useMessages } from "@/i18n"
import { cn } from "@/lib/utils"

import {
  projectState,
  standing,
  STANDINGS,
  type Standing,
} from "../lib/project-state"
import { subscriptionsMessages } from "../messages"
import type { ProjectRow } from "../types"

/** How many projects stand where. */
export function countStandings(
  projects: ProjectRow[]
): Record<Standing, number> {
  const counts = { inPlay: 0, warmingUp: 0, booked: 0, bench: 0 }
  for (const project of projects) counts[standing(project)] += 1
  return counts
}

type ScoreboardProps = {
  projects: ProjectRow[]
  /** The tile that filters the list; null = all projects. */
  selected: Standing | null
  onSelect: (standing: Standing | null) => void
}

/**
 * Four big figures: where the projects stand. Each says in plain words what it counts and filters
 * the list below; pressed again it shows all of them.
 */
export function Scoreboard({ projects, selected, onSelect }: ScoreboardProps) {
  const { scoreboard: t } = useMessages(subscriptionsMessages)
  const counts = countStandings(projects)
  const red = projects.some((p) => {
    const state = projectState(p)
    return state === "critical" || state === "failed"
  })
  const marks: Record<Standing, ReactNode> = {
    inPlay: <span className="size-2 rounded-full bg-status-good" />,
    warmingUp: <Spinner className="size-3.5 text-secondary" />,
    // A referee's card: red as soon as one project is down or failed to deploy.
    booked: (
      <span
        className={cn(
          "h-3.5 w-2.5 rotate-12 rounded-[2px]",
          red ? "bg-status-critical" : "bg-status-warning"
        )}
      />
    ),
    bench: (
      <span className="size-2.5 rounded-full border border-dashed border-gray-alpha-700" />
    ),
  }

  return (
    <DashboardBackdrop className="grid grid-cols-2 @3xl/main:grid-cols-4">
      {STANDINGS.map((key) => {
        const count = counts[key]
        const active = selected === key
        return (
          <button
            key={key}
            type="button"
            aria-pressed={active}
            disabled={count === 0}
            onClick={() => onSelect(active ? null : key)}
            className={cn(
              "flex min-w-0 flex-col items-start rounded-2xl border border-transparent bg-background p-4 text-start shadow-natural-xs focus-ring transition-colors sm:p-5 dark:border-gray-alpha-150",
              count > 0 && "hover:border-gray-alpha-300",
              active && "border-foreground! hover:border-foreground"
            )}
          >
            <span className="flex w-full items-center justify-between gap-2">
              <span className="truncate text-sm font-medium text-foreground">
                {t.standings[key]}
              </span>
              <span aria-hidden className="center size-4 shrink-0">
                {count > 0 ? marks[key] : null}
              </span>
            </span>
            <span
              className={cn(
                "mt-2 font-heading text-[2.5rem] leading-none font-medium tracking-[-0.02em] tabular-nums",
                count > 0 ? "text-foreground" : "text-gray-alpha-400"
              )}
            >
              {count}
            </span>
            <span className="mt-2 text-xs leading-4 text-secondary">
              {t.hints[key]}
            </span>
          </button>
        )
      })}
    </DashboardBackdrop>
  )
}
