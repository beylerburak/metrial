import { TickScale } from "@/components/shared/tick-scale"
import { useMessages } from "@/i18n"
import { cn } from "@/lib/utils"

import { levelOf, type Level } from "../lib/format"
import { dashboardMessages } from "../messages"

/** Foreground fill; severity switches to the status hues. */
const FILL: Record<Level, string> = {
  normal: "bg-foreground",
  high: "bg-status-warning",
  full: "bg-status-critical",
}

type MeterProps = {
  label: string
  /** 0-100 */
  percent: number
  /** Value text on the right, e.g. "22.5 GB of 94 GB". */
  value: string
}

/** One ratio against its limit: label, value and percent, read off a ruler of ticks. */
export function Meter({ label, percent, value }: MeterProps) {
  const t = useMessages(dashboardMessages).health
  const level = levelOf(percent)
  const rounded = Math.round(percent)

  return (
    <div className="flex flex-col gap-2">
      <div className="flex items-baseline justify-between gap-3">
        <span className="flex items-center gap-2 text-[13px] font-medium text-foreground">
          {label}
          {level !== "normal" ? (
            <span
              className={cn(
                "text-xs font-medium",
                level === "full" ? "text-error" : "text-amber-800"
              )}
            >
              {level === "full" ? t.full : t.high}
            </span>
          ) : null}
        </span>
        <span className="flex min-w-0 items-baseline gap-2.5 text-[13px] tabular-nums">
          <span className="truncate text-secondary">{value}</span>
          <span className="w-9 shrink-0 text-right font-medium text-foreground">
            {rounded}%
          </span>
        </span>
      </div>
      <div
        role="meter"
        aria-label={label}
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={rounded}
        aria-valuetext={`${rounded}% (${value})`}
      >
        <TickScale percent={percent} fillClassName={FILL[level]} />
      </div>
    </div>
  )
}
