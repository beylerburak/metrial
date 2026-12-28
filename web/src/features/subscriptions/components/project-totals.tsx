import { CircleAlertIcon } from "lucide-react"
import type { ReactNode } from "react"

import { DashboardBackdrop } from "@/components/shared/dashboard-tile"
import { Spinner } from "@/components/ui/spinner"
import { useMessages } from "@/i18n"
import { cn } from "@/lib/utils"

import {
  projectState,
  projectGroup,
  PROJECT_GROUPS,
  type ProjectGroup,
} from "../lib/project-state"
import { subscriptionsMessages } from "../messages"
import type { ProjectRow } from "../types"

/** How many projects each figure counts. */
export function countByStatus(
  projects: ProjectRow[]
): Record<ProjectGroup, number> {
  const counts = { live: 0, deploying: 0, attention: 0, suspended: 0 }
  for (const project of projects) counts[projectGroup(project)] += 1
  return counts
}

type ProjectTotalsProps = {
  projects: ProjectRow[]
  /** The tile that filters the list; null = all projects. */
  selected: ProjectGroup | null
  onSelect: (group: ProjectGroup | null) => void
}

/** How many projects are live, deploying, need attention or are suspended; a figure filters the list. */
export function ProjectTotals({
  projects,
  selected,
  onSelect,
}: ProjectTotalsProps) {
  const { summary: t } = useMessages(subscriptionsMessages)
  const counts = countByStatus(projects)
  const red = projects.some((p) => {
    const state = projectState(p)
    return state === "critical" || state === "failed"
  })
  const marks: Record<ProjectGroup, ReactNode> = {
    live: <span className="size-2 rounded-full bg-status-good" />,
    deploying: <Spinner className="size-3.5 text-secondary" />,
    attention: (
      <CircleAlertIcon
        strokeWidth={1.75}
        className={cn("size-4", red ? "text-error" : "text-status-warning")}
      />
    ),
    suspended: (
      <span className="size-2.5 rounded-full border border-dashed border-gray-alpha-700" />
    ),
  }

  return (
    <DashboardBackdrop className="grid grid-cols-2 @3xl/main:grid-cols-4">
      {PROJECT_GROUPS.map((key) => {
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
                {t.groups[key]}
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
          </button>
        )
      })}
    </DashboardBackdrop>
  )
}
