import {
  CircleAlertIcon,
  CircleCheckIcon,
  CircleDashedIcon,
  CircleDotIcon,
  CircleMinusIcon,
  type LucideIcon,
} from "lucide-react"

import type { FlowTone } from "@/components/shared/flow-map"
import { cn } from "@/lib/utils"

import type { NodeInfo } from "../lib/describe"

// The same tone colours and icons as the cards (flow-map/flow-card.tsx keeps them private).
const TONE_CLASS: Record<FlowTone, string> = {
  success: "text-green-700",
  warning: "text-amber-700",
  danger: "text-red-700",
  info: "text-blue-700",
  neutral: "text-secondary",
}

const TONE_ICON: Record<FlowTone, LucideIcon> = {
  success: CircleCheckIcon,
  warning: CircleDashedIcon,
  danger: CircleAlertIcon,
  info: CircleDotIcon,
  neutral: CircleMinusIcon,
}

/** The card's status line: tone icon and label, memory on the right. */
export function NodeStatusLine({ info }: { info: NodeInfo }) {
  const { status, meta } = info
  const Icon = status.icon ?? TONE_ICON[status.tone]
  return (
    <div className="flex items-center justify-between gap-2 text-xm">
      <span
        className={cn(
          "flex min-w-0 items-center gap-1.5",
          TONE_CLASS[status.tone]
        )}
      >
        <Icon aria-hidden strokeWidth={1.5} className="size-3.5 shrink-0" />
        <span className="truncate">{status.label}</span>
      </span>
      {meta ? (
        <span className="shrink-0 text-secondary tabular-nums">{meta}</span>
      ) : null}
    </div>
  )
}
