import { Badge } from "@/components/ui/badge"
import { useMessages } from "@/i18n"

import { planMessages } from "../plan-messages"
import type { RunItemStatus, RunStatus } from "../plan-types"

const VARIANT = {
  running: "info",
  succeeded: "success",
  partial: "warning",
  failed: "destructive",
  skipped: "default",
  pending: "default",
} as const

/** Status of a plan run, or of one item of a run. */
export function PlanRunBadge({
  status,
  item,
}: {
  status: RunStatus | RunItemStatus
  /** Item statuses ("Waiting" instead of a run status). */
  item?: boolean
}) {
  const t = useMessages(planMessages)
  const label = item
    ? t.itemStatus[status as RunItemStatus]
    : t.runStatus[status as RunStatus]
  return (
    <Badge size="sm" variant={VARIANT[status] ?? "default"}>
      {label ?? status}
    </Badge>
  )
}
