import { cn } from "@/lib/utils"

/** Ticks of a full scale: one per 2%, a long one every 10%. */
const STEPS = 51

/**
 * A ratio read off a ruler (the mark's motif): 0–100% as ticks hanging from a common edge, long
 * ones every 10%. Ticks up to `percent` take `fillClassName`, the rest stay faint. Decorative:
 * the caller carries the `role="meter"` and the value text.
 */
export function TickScale({
  percent,
  fillClassName = "bg-foreground",
  className,
}: {
  percent: number
  fillClassName?: string
  className?: string
}) {
  // Any use at all lights the first tick.
  const filled = percent > 0 ? Math.floor(Math.min(percent, 100) / 2) + 1 : 0
  return (
    <div
      aria-hidden
      className={cn("flex h-3 items-start justify-between", className)}
    >
      {Array.from({ length: STEPS }, (_, i) => (
        <span
          key={i}
          className={cn(
            "w-0.5 transition-colors",
            i % 5 === 0 ? "h-3" : "h-[7px]",
            i < filled ? fillClassName : "bg-gray-alpha-200"
          )}
        />
      ))}
    </div>
  )
}

export type TickSegment = { key: string; value: number; className: string }

/** At most this many blocks; larger totals are drawn in proportion. */
const MAX_BLOCKS = 60

/** A total split into parts, one block per item (in proportion above 60 items). */
export function TickParts({
  segments,
  className,
}: {
  segments: TickSegment[]
  className?: string
}) {
  const total = segments.reduce((sum, s) => sum + s.value, 0)
  const scale = total > MAX_BLOCKS ? MAX_BLOCKS / total : 1
  return (
    <div aria-hidden className={cn("flex h-3 gap-[3px]", className)}>
      {segments.flatMap((s) =>
        Array.from(
          {
            length: s.value > 0 ? Math.max(1, Math.round(s.value * scale)) : 0,
          },
          (_, i) => (
            <span
              key={`${s.key}${i}`}
              className={cn("h-full min-w-0.5 flex-1", s.className)}
            />
          )
        )
      )}
    </div>
  )
}
