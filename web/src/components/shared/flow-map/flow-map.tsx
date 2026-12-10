import "@xyflow/react/dist/base.css"

import { useCallback, useEffect, useMemo, useState } from "react"
import {
  Background,
  BackgroundVariant,
  ReactFlow,
  ReactFlowProvider,
  useReactFlow,
  useUpdateNodeInternals,
  useViewportStore,
  type NodeTypes,
  type EdgeTypes,
} from "@xyflow/react"
import { ExpandIcon, MaximizeIcon, MinusIcon, PlusIcon } from "lucide-react"

import { useMessages } from "@/i18n"
import { cn } from "@/lib/utils"
import { Button } from "@/components/ui/button"
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import {
  Tooltip,
  TooltipContent,
  TooltipProvider,
  TooltipTrigger,
} from "@/components/ui/tooltip"

import { CANVAS_PAD, CARD_W, cardHeight } from "./constants"
import { FlowCard, type FlowCardNode } from "./flow-card"
import { FlowLine, type FlowLineEdge } from "./flow-line"
import { FlowHoverContext } from "./hover-context"
import { layoutFlow, validEdges } from "./layout"
import { flowMapMessages } from "./messages"
import type { FlowEdge, FlowNode } from "./types"

const nodeTypes: NodeTypes = { card: FlowCard }
const edgeTypes: EdgeTypes = { line: FlowLine }
/** Space kept between the content and the canvas edge; the bottom clears the controls. */
const FIT_PAD = { top: 32, right: 32, bottom: 48, left: 32 }
const MAX_FIT_ZOOM = 1
const MIN_HEIGHT = 240
const MAX_HEIGHT = 640

export type FlowMapProps = {
  nodes: FlowNode[]
  edges: FlowEdge[]
  ariaLabel: string
  className?: string
  /** Cards per row before a layer wraps; default 4. */
  maxPerRow?: number
  /** Aria/tooltip of the full-screen button; omit to hide the button. */
  expandLabel?: string
  /** Title of the full-screen dialog. */
  fullscreenTitle?: string
}

function ControlButton({
  label,
  className,
  onClick,
  children,
}: {
  label: string
  className?: string
  onClick: () => void
  children: React.ReactNode
}) {
  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <Button
          type="button"
          variant="outline"
          size="icon-2xs"
          aria-label={label}
          className={className}
          onClick={onClick}
        >
          {children}
        </Button>
      </TooltipTrigger>
      <TooltipContent>{label}</TooltipContent>
    </Tooltip>
  )
}

function Canvas({
  nodes,
  edges,
  maxPerRow,
  onExpand,
  expandLabel,
  remeasureKey,
}: Pick<FlowMapProps, "nodes" | "edges" | "maxPerRow" | "expandLabel"> & {
  onExpand?: () => void
  /** Bump to re-measure the card handles (after an enclosing CSS animation ends). */
  remeasureKey?: number
}) {
  const t = useMessages(flowMapMessages)
  const { zoomIn, zoomOut, setViewport } = useReactFlow()
  const updateNodeInternals = useUpdateNodeInternals()
  const [hovered, setHovered] = useState<string | null>(null)
  // The measured pane size; 0 until the container has been laid out.
  const paneW = useViewportStore((s) => s.width)
  const paneH = useViewportStore((s) => s.height)

  const { rfNodes, rfEdges, bounds } = useMemo(() => {
    const valid = validEdges(nodes, edges)
    const { positions, handles, routes, bounds } = layoutFlow(nodes, valid, {
      maxPerRow,
    })
    const rfNodes: FlowCardNode[] = nodes.map((node) => ({
      id: node.id,
      type: "card",
      position: positions.get(node.id) ?? { x: 0, y: 0 },
      width: CARD_W,
      height: cardHeight(node.footer?.length ?? 0),
      data: {
        node,
        inCount: handles.inCount.get(node.id) ?? 0,
        outCount: handles.outCount.get(node.id) ?? 0,
      },
      draggable: false,
      selectable: false,
      connectable: false,
    }))
    const rfEdges: FlowLineEdge[] = valid.map((e, i) => ({
      id: `${e.from}->${e.to}#${i}`,
      type: "line",
      source: e.from,
      target: e.to,
      sourceHandle: `out-${handles.sourceIndex[i]}`,
      targetHandle: `in-${handles.targetIndex[i]}`,
      selectable: false,
      focusable: false,
      data: {
        variant: e.variant,
        label: e.label,
        title: e.title,
        route: routes[i],
      },
    }))
    return { rfNodes, rfEdges, bounds }
  }, [nodes, edges, maxPerRow])

  // React Flow measures the handles in screen pixels divided by the zoom; the dialog's
  // zoom-in animation scales them while that happens, so measure again once it ended.
  useEffect(() => {
    if (remeasureKey) updateNodeInternals(nodes.map((n) => n.id))
  }, [remeasureKey, nodes, updateNodeInternals])

  // Our own fit instead of `fitView`: it needs the measured pane size (unknown on the
  // first frames, 0 while a dialog is opening) and the routed lines count as content.
  const { x: bx, y: by, width: bw, height: bh } = bounds
  const fit = useCallback(
    (duration = 0) => {
      if (paneW <= 0 || paneH <= 0 || bw <= 0 || bh <= 0) return
      const availW = paneW - FIT_PAD.left - FIT_PAD.right
      const availH = paneH - FIT_PAD.top - FIT_PAD.bottom
      const zoom = Math.max(
        0.1,
        Math.min(MAX_FIT_ZOOM, availW / bw, availH / bh)
      )
      void setViewport(
        {
          zoom,
          x: FIT_PAD.left + (availW - bw * zoom) / 2 - bx * zoom,
          y: FIT_PAD.top + (availH - bh * zoom) / 2 - by * zoom,
        },
        { duration }
      )
    },
    [paneW, paneH, bx, by, bw, bh, setViewport]
  )

  // Refit when the layout extent or the pane size changes (data refreshes, dialog open).
  useEffect(() => fit(0), [fit])

  const hover = useMemo(() => ({ hovered, setHovered }), [hovered])

  return (
    <FlowHoverContext.Provider value={hover}>
      <TooltipProvider delayDuration={300}>
        <ReactFlow
          nodes={rfNodes}
          edges={rfEdges}
          nodeTypes={nodeTypes}
          edgeTypes={edgeTypes}
          nodesDraggable={false}
          nodesConnectable={false}
          elementsSelectable={false}
          nodesFocusable={false}
          edgesFocusable={false}
          zoomOnScroll={false}
          panOnScroll={false}
          preventScrolling={false}
          zoomOnPinch
          zoomOnDoubleClick={false}
          panOnDrag
          minZoom={0.1}
          maxZoom={1.5}
          proOptions={{ hideAttribution: true }}
        >
          <Background
            variant={BackgroundVariant.Dots}
            gap={16}
            size={1}
            color="var(--gray-alpha-300)"
          />
        </ReactFlow>
        <div className="absolute bottom-3 left-3 z-10 flex gap-1.5">
          <div className="flex">
            <ControlButton
              label={t.zoomIn}
              className="rounded-r-none"
              onClick={() => void zoomIn({ duration: 150 })}
            >
              <PlusIcon strokeWidth={1.5} />
            </ControlButton>
            <ControlButton
              label={t.zoomOut}
              className="-ml-px rounded-none"
              onClick={() => void zoomOut({ duration: 150 })}
            >
              <MinusIcon strokeWidth={1.5} />
            </ControlButton>
            <ControlButton
              label={t.fit}
              className="-ml-px rounded-l-none"
              onClick={() => fit(150)}
            >
              <MaximizeIcon strokeWidth={1.5} />
            </ControlButton>
          </div>
          {onExpand && expandLabel && (
            <ControlButton label={expandLabel} onClick={onExpand}>
              <ExpandIcon strokeWidth={1.5} />
            </ControlButton>
          )}
        </div>
      </TooltipProvider>
    </FlowHoverContext.Provider>
  )
}

/**
 * A calm, read-only flow diagram of how a subscription is wired (docs/ui.md, "Flow map").
 * Entry points on top, services in the middle, data at the bottom, orthogonal connectors.
 */
export function FlowMap({
  nodes,
  edges,
  ariaLabel,
  className,
  maxPerRow = 4,
  expandLabel,
  fullscreenTitle,
}: FlowMapProps) {
  const [open, setOpen] = useState(false)
  const [settled, setSettled] = useState(0)
  const height = useMemo(() => {
    const { bounds } = layoutFlow(nodes, edges, { maxPerRow })
    return Math.min(
      MAX_HEIGHT,
      Math.max(MIN_HEIGHT, bounds.height + CANVAS_PAD * 2)
    )
  }, [nodes, edges, maxPerRow])

  return (
    <>
      <div
        role="group"
        aria-label={ariaLabel}
        className={cn(
          "relative overflow-hidden rounded-xl border border-gray-alpha-150 bg-gray-alpha-50",
          className
        )}
        style={{ height }}
      >
        <ReactFlowProvider>
          <Canvas
            nodes={nodes}
            edges={edges}
            maxPerRow={maxPerRow}
            expandLabel={expandLabel}
            onExpand={expandLabel ? () => setOpen(true) : undefined}
          />
        </ReactFlowProvider>
      </div>
      {expandLabel && (
        <Dialog open={open} onOpenChange={setOpen}>
          <DialogContent
            className="h-[86vh] w-[92vw] max-w-none grid-rows-[auto_1fr] sm:max-w-none"
            aria-describedby={undefined}
            onAnimationEnd={() => setSettled((n) => n + 1)}
          >
            <DialogHeader>
              <DialogTitle>{fullscreenTitle ?? ariaLabel}</DialogTitle>
            </DialogHeader>
            <div
              role="group"
              aria-label={ariaLabel}
              className="relative min-h-0 overflow-hidden rounded-xl border border-gray-alpha-150 bg-gray-alpha-50"
            >
              <ReactFlowProvider>
                <Canvas
                  nodes={nodes}
                  edges={edges}
                  maxPerRow={maxPerRow}
                  remeasureKey={settled}
                />
              </ReactFlowProvider>
            </div>
          </DialogContent>
        </Dialog>
      )}
    </>
  )
}
