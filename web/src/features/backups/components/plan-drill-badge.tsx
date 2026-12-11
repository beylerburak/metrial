import { CircleCheckIcon, CircleHelpIcon, CircleXIcon } from "lucide-react"

import { MutedCell } from "@/components/shared/data-view"
import { Badge } from "@/components/ui/badge"
import { useMessages } from "@/i18n"

import { drillMessages } from "../drill-messages"
import type { DrillOverview } from "../drill-types"

/**
 * The restore tests of the subscriptions one plan covers, as one badge: "N failed" first, else
 * "N untested", else "All passed"; "—" while loading or when the plan covers no subscription
 * with a backup.
 */
export function PlanDrillBadge({
  rows,
}: {
  /** The overview rows the plan covers; undefined while the overview loads. */
  rows: DrillOverview[] | undefined
}) {
  const t = useMessages(drillMessages).overview.plans
  const failed = rows?.filter((r) => r.state === "failed").length ?? 0
  const untested = rows?.filter((r) => r.state === "untested").length ?? 0
  if (failed > 0) {
    return (
      <Badge variant="destructive" size="sm">
        <CircleXIcon aria-hidden strokeWidth={1.5} />
        {t.failed(failed)}
      </Badge>
    )
  }
  if (untested > 0) {
    return (
      <Badge variant="warning" size="sm">
        <CircleHelpIcon aria-hidden strokeWidth={1.5} />
        {t.untested(untested)}
      </Badge>
    )
  }
  if (rows && rows.length > 0) {
    return (
      <Badge variant="success" size="sm">
        <CircleCheckIcon aria-hidden strokeWidth={1.5} />
        {t.allPassed}
      </Badge>
    )
  }
  return <MutedCell>—</MutedCell>
}
