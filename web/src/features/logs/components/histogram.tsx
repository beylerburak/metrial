import { DashboardTile } from "@/components/shared/dashboard-tile"
import { useLocale, useMessages } from "@/i18n"
import { cn } from "@/lib/utils"

import { logsMessages } from "../messages"
import type { LogBucket } from "../types"

type Series = Exclude<keyof LogBucket, "start">

/** Bottom to top; theme tokens only (the chart palette, amber for client errors). */
const SERIES: { key: Series; className: string }[] = [
  { key: "s2xx", className: "bg-chart-success-stroke" },
  { key: "s3xx", className: "bg-chart-primary-stroke" },
  { key: "s4xx", className: "bg-amber-500" },
  { key: "s5xx", className: "bg-chart-error-stroke" },
  { key: "error", className: "bg-chart-4" },
]

const total = (b: LogBucket) => b.s2xx + b.s3xx + b.s4xx + b.s5xx + b.error

/** Two equal "nice" steps (1, 2 or 5 × 10^n) covering `max`: the y ticks are 0 / step / 2·step. */
function niceMax(max: number): number {
  const raw = Math.max(max / 2, 1)
  const mag = 10 ** Math.floor(Math.log10(raw))
  const step = [1, 2, 5, 10].map((m) => m * mag).find((s) => s >= raw) ?? raw
  return 2 * step
}

/**
 * Stacked bars of the matching lines per time bucket, in the style of the monitoring charts
 * (dashboard tile, three grid lines, y ticks, first and last time under the plot). A bar with
 * lines is a button: it narrows the search to its bucket.
 */
export function Histogram({
  buckets,
  bucketSeconds,
  onSelect,
}: {
  buckets: LogBucket[]
  bucketSeconds: number
  onSelect: (from: Date, to: Date) => void
}) {
  const t = useMessages(logsMessages)
  const locale = useLocale()
  const max = niceMax(Math.max(0, ...buckets.map(total)))
  const ticks = [max, max / 2, 0]
  const when = (d: Date) =>
    d.toLocaleString(locale, {
      month: "short",
      day: "2-digit",
      hour: "2-digit",
      minute: "2-digit",
      ...(bucketSeconds < 60 ? { second: "2-digit" } : {}),
    })
  // One second is the finest window.
  const narrowable = bucketSeconds > 1
  const last = buckets.at(-1)
  const end = last
    ? new Date(new Date(last.start).getTime() + bucketSeconds * 1000)
    : null

  return (
    <DashboardTile
      label={t.histogram}
      actions={
        <ul className="m-0 flex list-none flex-wrap items-center gap-x-3 gap-y-1 p-0">
          {SERIES.map(({ key, className }) => (
            <li
              key={key}
              className="flex items-center gap-1.5 text-xs text-secondary"
            >
              <span
                aria-hidden
                className={cn("size-2.5 rounded-xs", className)}
              />
              {t.legend[key]}
            </li>
          ))}
        </ul>
      }
    >
      <div className="mt-3 grid grid-cols-[auto_minmax(0,1fr)] gap-x-2">
        <div className="relative h-28 text-right text-xs text-subtle tabular-nums">
          {ticks.map((tick, i) => (
            <span
              key={i}
              className="absolute right-0 -translate-y-1/2 whitespace-nowrap"
              style={{ top: `${(1 - tick / max) * 100}%` }}
            >
              {tick.toLocaleString(locale)}
            </span>
          ))}
          <span className="invisible block h-0 overflow-hidden">
            {max.toLocaleString(locale)}
          </span>
        </div>
        <div className="relative h-28">
          {ticks.map((tick, i) => (
            <div
              key={i}
              aria-hidden
              className="absolute inset-x-0 border-t border-gray-alpha-200"
              style={{ top: `${(1 - tick / max) * 100}%` }}
            />
          ))}
          <div className="absolute inset-0 flex items-stretch gap-px">
            {buckets.map((bucket) => {
              const sum = total(bucket)
              const start = new Date(bucket.start)
              const label = t.bar(when(start), sum)
              return (
                <button
                  key={bucket.start}
                  type="button"
                  title={label}
                  aria-label={label}
                  disabled={!sum || !narrowable}
                  onClick={() =>
                    onSelect(
                      start,
                      new Date(start.getTime() + bucketSeconds * 1000)
                    )
                  }
                  className="group/bar flex min-w-0 flex-1 flex-col justify-end rounded-xs focus-ring enabled:cursor-pointer enabled:hover:bg-gray-alpha-100"
                >
                  <span
                    className="flex w-full flex-col-reverse overflow-hidden rounded-t-xs"
                    style={{ height: `${(sum / max) * 100}%` }}
                  >
                    {SERIES.map(({ key, className }) =>
                      bucket[key] ? (
                        <span
                          key={key}
                          className={className}
                          style={{ height: `${(bucket[key] / sum) * 100}%` }}
                        />
                      ) : null
                    )}
                  </span>
                </button>
              )
            })}
          </div>
        </div>
        <div />
        <div className="mt-2 flex justify-between text-xs text-subtle">
          {buckets[0] ? (
            <time dateTime={buckets[0].start}>
              {when(new Date(buckets[0].start))}
            </time>
          ) : null}
          {end ? <time dateTime={end.toISOString()}>{when(end)}</time> : null}
        </div>
      </div>
    </DashboardTile>
  )
}
