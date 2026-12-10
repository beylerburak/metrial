import { useContext, type KeyboardEvent } from "react"
import { Handle, Position, type Node, type NodeProps } from "@xyflow/react"
import {
  CircleAlertIcon,
  CircleCheckIcon,
  CircleDashedIcon,
  CircleDotIcon,
  CircleMinusIcon,
  type LucideIcon,
} from "lucide-react"

import { cn } from "@/lib/utils"

import { CARD_BODY_H, CARD_W, FOOTER_ROW_H } from "./constants"
import { FlowHoverContext } from "./hover-context"
import type { FlowNode, FlowTone } from "./types"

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

export type FlowCardData = {
  node: FlowNode
  inCount: number
  outCount: number
}

export type FlowCardNode = Node<FlowCardData, "card">

function handleLeft(index: number, count: number): string {
  return `${((index + 1) / (count + 1)) * 100}%`
}

const HANDLE_CLASS =
  "!pointer-events-none !size-1 !min-h-0 !min-w-0 !border-0 !bg-transparent !opacity-0"

export function FlowCard({ data }: NodeProps<FlowCardNode>) {
  const { node, inCount, outCount } = data
  const { setHovered, selected } = useContext(FlowHoverContext)
  const isSelected = selected === node.id
  const { status, meta, footer } = node
  const StatusIcon = status ? (status.icon ?? TONE_ICON[status.tone]) : null
  const MetaIcon = node.metaIcon
  const selectable = Boolean(node.onSelect)

  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    if (!node.onSelect || e.target !== e.currentTarget) return
    if (e.key === "Enter" || e.key === " ") {
      e.preventDefault()
      node.onSelect()
    }
  }

  return (
    <div
      className="relative"
      style={{ width: CARD_W }}
      onMouseEnter={() => setHovered(node.id)}
      onMouseLeave={() => setHovered(null)}
    >
      {Array.from({ length: inCount }, (_, i) => (
        <Handle
          key={`in-${i}`}
          id={`in-${i}`}
          type="target"
          position={Position.Top}
          isConnectable={false}
          className={HANDLE_CLASS}
          style={{ left: handleLeft(i, inCount) }}
        />
      ))}
      <div
        role={selectable ? "button" : undefined}
        aria-pressed={selectable ? isSelected : undefined}
        tabIndex={selectable ? 0 : undefined}
        onClick={node.onSelect}
        onKeyDown={selectable ? onKeyDown : undefined}
        className={cn(
          "pointer-events-auto overflow-hidden rounded-xl border bg-background text-left shadow-natural-xs",
          isSelected
            ? "border-foreground ring-1 ring-foreground"
            : "border-gray-alpha-200",
          selectable && "cursor-pointer focus-ring transition-colors",
          selectable && !isSelected && "hover:border-gray-alpha-400"
        )}
      >
        <div
          className={cn("p-3", node.muted && "opacity-60")}
          style={{ height: CARD_BODY_H }}
        >
          <div className="flex items-center gap-2.5">
            <div className="grid size-8 shrink-0 place-items-center rounded-[10px] border border-gray-alpha-150 bg-background">
              {node.icon}
            </div>
            <div className="min-w-0">
              <div className="truncate text-sm font-medium text-foreground">
                {node.title}
              </div>
              {node.subtitle && (
                <div className="truncate text-xm text-secondary">
                  {node.subtitle}
                </div>
              )}
            </div>
          </div>
          <div className="mt-2.5 flex items-center justify-between gap-2 text-xm">
            {status && StatusIcon ? (
              <span
                className={cn(
                  "flex min-w-0 items-center gap-1.5",
                  TONE_CLASS[status.tone]
                )}
              >
                <StatusIcon
                  aria-hidden
                  strokeWidth={1.5}
                  className="size-3.5 shrink-0"
                />
                <span className="truncate">{status.label}</span>
              </span>
            ) : (
              <span />
            )}
            {meta && (
              <span className="flex shrink-0 items-center gap-1.5 text-secondary tabular-nums">
                {MetaIcon && (
                  <MetaIcon
                    aria-hidden
                    strokeWidth={1.5}
                    className="size-3.5 shrink-0"
                  />
                )}
                {meta}
              </span>
            )}
          </div>
        </div>
        {footer?.map((row, i) => {
          const RowIcon = row.icon
          return (
            <div
              key={i}
              className="flex items-center gap-2 border-t border-gray-alpha-150 bg-gray-alpha-50 px-3 text-xm text-secondary"
              style={{ height: FOOTER_ROW_H }}
            >
              <RowIcon
                aria-hidden
                strokeWidth={1.5}
                className="size-3.5 shrink-0"
              />
              <span className="truncate">{row.label}</span>
            </div>
          )
        })}
      </div>
      {Array.from({ length: outCount }, (_, i) => (
        <Handle
          key={`out-${i}`}
          id={`out-${i}`}
          type="source"
          position={Position.Bottom}
          isConnectable={false}
          className={HANDLE_CLASS}
          style={{ left: handleLeft(i, outCount) }}
        />
      ))}
    </div>
  )
}
