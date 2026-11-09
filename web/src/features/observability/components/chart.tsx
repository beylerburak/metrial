import { useState, type ReactNode } from "react"

import { DashboardTile, TileToggle } from "@/components/shared/dashboard-tile"
import { useLocale, useMessages } from "@/i18n"

import { observabilityMessages } from "../messages"

type Point = { time: string; value: number }

type ChartProps = {
  label: string
  points: Point[]
  empty: string
  /** Headline value under the label (defaults to the series maximum). */
  value?: ReactNode
  hint?: ReactNode
  /** Formats axis ticks and the default headline. */
  format?: (value: number) => string
  /** Offer a Linear / Log toggle. */
  scaleToggle?: boolean
  /** Line colour token. */
  tone?: "primary" | "success" | "error"
  /** Smallest y-tick step: 1 for counts (the default format), 0.5 for custom formats. */
  minStep?: number
}

const TONE = {
  primary: "var(--chart-primary-stroke)",
  success: "var(--chart-success-stroke)",
  error: "var(--chart-error-stroke)",
}

const HEIGHT = 100

/**
 * Two equal, "nice" steps (1, 2 or 5 × 10^n, at least `minStep`) that cover `max`, so the
 * three y ticks are distinct and readable: 0 / 0.5 / 1, 0 / 1 / 2, 0 / 50 / 100…
 */
function niceTicks(max: number, minStep: number): [number, number, number] {
  const raw = Math.max(max / 2, minStep)
  const mag = 10 ** Math.floor(Math.log10(raw))
  const step =
    [1, 2, 5, 10].map((m) => m * mag).find((s) => s >= raw - 1e-9) ?? 10 * mag
  return [2 * step, step, 0]
}

/**
 * Line chart in a dashboard tile: label + headline value, optional Linear/Log
 * toggle, three horizontal grid lines (`gray-alpha-200`), y ticks on the left, the first and
 * last time under the plot, a 1.5px line. Dependency-free SVG; theme tokens only.
 */
export function Chart({
  label,
  points,
  empty,
  value,
  hint,
  format: formatProp,
  scaleToggle = false,
  tone = "primary",
  minStep,
}: ChartProps) {
  const format = formatProp ?? ((v: number) => Math.round(v).toLocaleString())
  const t = useMessages(observabilityMessages)
  const locale = useLocale()
  const [scale, setScale] = useState<"linear" | "log">("linear")
  const peak = Math.max(0, ...points.map((p) => p.value))
  const ticks = niceTicks(peak, minStep ?? (formatProp ? 0.5 : 1))
  const max = ticks[0]
  const log = scale === "log"
  const y = (v: number) => {
    const ratio = log ? Math.log10(1 + v) / Math.log10(1 + max) : v / max
    return HEIGHT - ratio * HEIGHT
  }
  const path = points
    .map(
      (p, i) =>
        `${i ? "L" : "M"}${points.length > 1 ? (i / (points.length - 1)) * 600 : 0},${y(p.value)}`
    )
    .join(" ")
  const time = (iso: string) =>
    new Date(iso).toLocaleString(locale, {
      month: "short",
      day: "2-digit",
      hour: "2-digit",
      minute: "2-digit",
    })

  return (
    <DashboardTile
      label={label}
      value={value ?? (points.length ? format(peak) : "—")}
      hint={hint}
      actions={
        scaleToggle && points.length ? (
          <TileToggle
            label={t.scale}
            value={scale}
            onChange={setScale}
            options={[
              { value: "linear", label: t.linear },
              { value: "log", label: t.log },
            ]}
          />
        ) : undefined
      }
    >
      {points.length ? (
        <div className="mt-3 grid grid-cols-[auto_minmax(0,1fr)] gap-x-2">
          <div className="relative h-40 text-right text-xs text-subtle tabular-nums">
            {ticks.map((tick, i) => (
              <span
                key={i}
                className="absolute right-0 -translate-y-1/2 whitespace-nowrap"
                style={{ top: `${(y(tick) / HEIGHT) * 100}%` }}
              >
                {format(tick)}
              </span>
            ))}
            {/* Reserve the widest label's width. */}
            <span className="invisible block h-0 overflow-hidden">
              {format(max)}
            </span>
          </div>
          <div className="relative h-40">
            {ticks.map((tick, i) => (
              <div
                key={i}
                aria-hidden
                className="absolute inset-x-0 border-t border-gray-alpha-200"
                style={{ top: `${(y(tick) / HEIGHT) * 100}%` }}
              />
            ))}
            <svg
              viewBox={`0 0 600 ${HEIGHT}`}
              role="img"
              aria-label={label}
              className="absolute inset-0 h-full w-full overflow-visible"
              preserveAspectRatio="none"
            >
              <path
                d={path}
                stroke={TONE[tone]}
                strokeWidth="1.5"
                strokeLinejoin="round"
                vectorEffect="non-scaling-stroke"
                fill="none"
              />
            </svg>
          </div>
          <div />
          <div className="mt-2 flex justify-between text-xs text-subtle">
            <time dateTime={points[0].time}>{time(points[0].time)}</time>
            <time dateTime={points[points.length - 1].time}>
              {time(points[points.length - 1].time)}
            </time>
          </div>
        </div>
      ) : (
        <div className="mt-3 center h-40 text-sm text-subtle">{empty}</div>
      )}
    </DashboardTile>
  )
}
