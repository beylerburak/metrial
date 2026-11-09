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

/** One ratio against its limit: 13px label, value and percent, a 6px bar on a gray-alpha track. */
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
                level === "full" ? "text-error" : "text-status-warning"
              )}
            >
              {level === "full" ? t.full : t.high}
            </span>
          ) : null}
        </span>
        <span className="truncate text-xs text-secondary tabular-nums">
          {value} · {rounded}%
        </span>
      </div>
      <div
        role="meter"
        aria-label={label}
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={rounded}
        aria-valuetext={`${rounded}% (${value})`}
        className="h-1.5 w-full overflow-hidden rounded-full bg-gray-alpha-100"
      >
        <div
          className={cn("h-full rounded-full transition-[width]", FILL[level])}
          style={{ width: `${Math.max(percent, percent > 0 ? 2 : 0)}%` }}
        />
      </div>
    </div>
  )
}
