import { cn } from "@/lib/utils"

/** The Metrial M as a constellation; its last star is the one that is missing. */
const POINTS = [
  [7, 31],
  [8, 9],
  [20, 21],
  [32, 8],
] as const
const MISSING = [34, 30] as const

/** Faint stars around it, twinkling out of step. */
const SPECKS = [
  [14, 4, 0],
  [25, 32, 0.9],
  [39, 17, 1.7],
] as const

const STAR =
  "M0 -5.2 1.5 -1.7 5.2 -1.4 2.4 1.1 3.2 4.8 0 2.8 -3.2 4.8 -2.4 1.1 -5.2 -1.4 -1.5 -1.7Z"

/**
 * Lights up while its `group/star` is hovered or focused, and stays lit with `lit`: the last line
 * draws itself and the missing star fills.
 */
export function StarConstellation({
  lit,
  className,
}: {
  lit: boolean
  className?: string
}) {
  return (
    <svg
      viewBox="0 0 42 38"
      aria-hidden
      className={cn("overflow-visible", className)}
    >
      {SPECKS.map(([x, y, delay]) => (
        <circle
          key={x}
          cx={x}
          cy={y}
          r={0.7}
          className="animate-pulse fill-gray-alpha-500 motion-reduce:animate-none"
          style={{ animationDelay: `${delay}s`, animationDuration: "2.8s" }}
        />
      ))}
      <polyline
        points={POINTS.map((p) => p.join(",")).join(" ")}
        className="fill-none stroke-gray-alpha-400"
        strokeWidth={1.1}
      />
      <line
        x1={POINTS[3][0]}
        y1={POINTS[3][1]}
        x2={MISSING[0]}
        y2={MISSING[1]}
        pathLength={1}
        strokeDasharray={1}
        strokeWidth={1.1}
        className={cn(
          "stroke-amber-500 transition-[stroke-dashoffset] duration-500 ease-out motion-reduce:transition-none",
          lit
            ? "[stroke-dashoffset:0]"
            : "[stroke-dashoffset:1] group-hover/star:[stroke-dashoffset:0] group-focus-visible/star:[stroke-dashoffset:0]"
        )}
      />
      {POINTS.map(([x, y]) => (
        <circle
          key={`${x}-${y}`}
          cx={x}
          cy={y}
          r={2.1}
          className="fill-foreground"
        />
      ))}
      <g transform={`translate(${MISSING.join(" ")})`}>
        <path
          d={STAR}
          strokeWidth={0.9}
          strokeLinejoin="round"
          className={cn(
            "transition-all delay-200 duration-300 ease-out motion-reduce:transition-none",
            lit
              ? "scale-125 rotate-[72deg] fill-amber-400 stroke-amber-500"
              : "fill-background stroke-gray-alpha-500 [stroke-dasharray:1.6_1.2] group-hover/star:scale-125 group-hover/star:rotate-[72deg] group-hover/star:fill-amber-400 group-hover/star:stroke-amber-500 group-hover/star:[stroke-dasharray:none] group-focus-visible/star:scale-125 group-focus-visible/star:fill-amber-400 group-focus-visible/star:stroke-amber-500"
          )}
        />
      </g>
    </svg>
  )
}
