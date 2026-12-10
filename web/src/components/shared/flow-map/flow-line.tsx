import { useContext } from "react"
import {
  BaseEdge,
  EdgeLabelRenderer,
  type Edge,
  type EdgeProps,
} from "@xyflow/react"

import { FlowHoverContext } from "./hover-context"
import { roundedPath } from "./path"
import type { EdgeRoute } from "./routing"
import type { FlowEdge } from "./types"

export type FlowLineData = {
  variant: FlowEdge["variant"]
  label?: string
  title?: string
  /** Lanes and channel from the layout; the endpoints come from the handles. */
  route: EdgeRoute
}

export type FlowLineEdge = Edge<FlowLineData, "line">

const CORNER_RADIUS = 8
const LABEL_OFFSET = 18

const DASH: Record<FlowEdge["variant"], string | undefined> = {
  solid: undefined,
  dashed: "5 4",
  dotted: "1.5 4",
}

export function FlowLine({
  id,
  source,
  target,
  sourceX,
  sourceY,
  targetX,
  targetY,
  data,
}: EdgeProps<FlowLineEdge>) {
  const { hovered, selected } = useContext(FlowHoverContext)
  const route = data?.route
  const y1 = route?.y1 ?? (sourceY + targetY) / 2
  const y2 = route?.y2 ?? y1
  const path = roundedPath(
    [
      { x: sourceX, y: sourceY },
      { x: sourceX, y: y1 },
      ...(route?.cx !== undefined
        ? [
            { x: route.cx, y: y1 },
            { x: route.cx, y: y2 },
          ]
        : []),
      { x: targetX, y: y2 },
      { x: targetX, y: targetY },
    ],
    CORNER_RADIUS
  )
  // On the last vertical, just above the target.
  const labelX = targetX
  const labelY = targetY - LABEL_OFFSET
  const variant = data?.variant ?? "solid"
  const touches = (id: string | null) =>
    id !== null && (id === source || id === target)
  const hoverActive = touches(hovered)
  // A selection keeps its lines lit; only hovering dims the others.
  const active = hoverActive || touches(selected)
  const dimmed = hovered !== null && !hoverActive
  const markerId = `flow-arrow-${id}`

  return (
    <g
      className="flow-edge"
      data-active={active || undefined}
      style={{ opacity: dimmed ? 0.35 : 1 }}
    >
      <defs>
        <marker
          id={markerId}
          markerUnits="userSpaceOnUse"
          markerWidth={7}
          markerHeight={7}
          refX={6}
          refY={3.5}
          orient="auto"
        >
          <path d="M0 0.5 L6.5 3.5 L0 6.5 z" className="flow-edge-arrow" />
        </marker>
      </defs>
      <BaseEdge
        id={id}
        path={path}
        markerEnd={`url(#${markerId})`}
        interactionWidth={0}
        className="flow-edge-path"
        style={{
          strokeDasharray: DASH[variant],
          strokeLinecap: variant === "dotted" ? "round" : "butt",
        }}
      />
      {data?.title && (
        <path
          d={path}
          fill="none"
          stroke="transparent"
          strokeWidth={12}
          style={{ pointerEvents: "stroke" }}
        >
          <title>{data.title}</title>
        </path>
      )}
      {data?.label && (
        <EdgeLabelRenderer>
          <div
            className="pointer-events-none absolute rounded-full border border-gray-alpha-200 bg-background px-1.5 text-2xs leading-4 font-medium text-secondary tabular-nums transition-opacity duration-150"
            style={{
              transform: `translate(-50%, -50%) translate(${labelX}px, ${labelY}px)`,
              opacity: dimmed ? 0.35 : 1,
            }}
          >
            {data.label}
          </div>
        </EdgeLabelRenderer>
      )}
    </g>
  )
}
