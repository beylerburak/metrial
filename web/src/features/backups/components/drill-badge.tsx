import {
  CircleCheckIcon,
  CircleHelpIcon,
  ClockAlertIcon,
  CircleXIcon,
  LoaderCircleIcon,
} from "lucide-react"

import { Badge } from "@/components/ui/badge"
import { useMessages } from "@/i18n"

import { drillMessages } from "../drill-messages"
import type { DrillStatus } from "../drill-types"

const LOOK = {
  ok: { variant: "success", icon: CircleCheckIcon },
  failed: { variant: "destructive", icon: CircleXIcon },
  running: { variant: "info", icon: LoaderCircleIcon },
  untested: { variant: "default", icon: CircleHelpIcon },
  stale: { variant: "warning", icon: ClockAlertIcon },
} as const

/** State of a restore test: icon and colour, never a bare dot. `untested` = no test yet, `stale` = the last pass is older than 14 days. */
export function DrillBadge({
  status,
}: {
  status: DrillStatus | "untested" | "stale"
}) {
  const t = useMessages(drillMessages)
  const { variant, icon: Icon } = LOOK[status]
  return (
    <Badge variant={variant} size="sm">
      <Icon
        aria-hidden
        strokeWidth={1.5}
        className={status === "running" ? "animate-spin" : undefined}
      />
      {t.status[status]}
    </Badge>
  )
}
