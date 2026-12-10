import "@xyflow/react/dist/base.css"

import { useCallback, useEffect, useMemo, useRef, useState } from "react"
import {
  Background,
  BackgroundVariant,
  ReactFlow,
  ReactFlowProvider,
  useReactFlow,
  useOptionsStore,
  useViewportStore,
  type NodeTypes,
  type EdgeTypes,
} from "@xyflow/react"
import {
  ExpandIcon,
  MaximizeIcon,
  MinusIcon,
  PlusIcon,
  ShrinkIcon,
  WorkflowIcon,
  XIcon,
} from "lucide-react"
import { Dialog as DialogPrimitive } from "radix-ui"

import { useMessages } from "@/i18n"
import { cn } from "@/lib/utils"
import { Button } from "@/components/ui/button"
import { Dialog, DialogPortal } from "@/components/ui/dialog"
import { IconTile } from "@/components/shared/icon-tile"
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
import { recentre, revealRect } from "./viewport"

const nodeTypes: NodeTypes = { card: FlowCard }
const edgeTypes: EdgeTypes = { line: FlowLine }
/** Space kept between the content and the canvas edge; the bottom clears the controls. */
const FIT_PAD = { top: 32, right: 32, bottom: 48, left: 32 }
const MAX_FIT_ZOOM = 1
const MIN_HEIGHT = 240
const MAX_HEIGHT = 640
/** Margin kept around a card that is panned into view. */
const REVEAL_MARGIN = 24
const REVEAL_MS = 200
/** After a selection change, a pane resize within this window (the aside opening) re-reveals. */
const REVEAL_WINDOW_MS = 500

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
  /** Muted second line under the title in the full-screen top bar. */
  fullscreenSubtitle?: string
  /** Docked right panel in full screen (400px); shown when non-null. */
  fullscreenAside?: React.ReactNode
  /** The selected card: highlighted, its lines stay lit, and it is panned into view. */
  selectedId?: string | null
  /** Click on the empty canvas (clear the selection here). */
  onPaneClick?: () => void
  /** Controlled full-screen state; the component manages it itself when undefined. */
  fullscreen?: boolean
  onFullscreenChange?: (open: boolean) => void
}

function ControlButton({
  label,
  className,
  onClick,
  children,
  ...rest
}: {
  label: string
  className?: string
  onClick: () => void
  children: React.ReactNode
} & Record<`data-${string}`, string | undefined>) {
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
          {...rest}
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
  selectedId = null,
  onPaneClick,
  expandLabel,
  fullscreen = false,
  onToggleFullscreen,
}: Pick<
  FlowMapProps,
  "nodes" | "edges" | "maxPerRow" | "selectedId" | "onPaneClick" | "expandLabel"
> & {
  fullscreen?: boolean
  onToggleFullscreen?: () => void
}) {
  const t = useMessages(flowMapMessages)
  const { zoomIn, zoomOut, setViewport, getViewport } = useReactFlow()
  const [hovered, setHovered] = useState<string | null>(null)
  // The measured pane size; 0 until the container has been laid out.
  const paneW = useViewportStore((s) => s.width)
  const paneH = useViewportStore((s) => s.height)
  const ready = useOptionsStore((s) => s.panZoom !== null)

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

  // The viewport follows the graph's shape, not its data: fit on the first measured pane
  // and when the layout bounds change; keep zoom and the centre point when only the pane
  // resizes (an aside opening); reveal a newly selected card that is out of view. Status
  // refreshes change neither, so user zoom and pan survive them.
  const nodesRef = useRef(rfNodes)
  useEffect(() => {
    nodesRef.current = rfNodes
  }, [rfNodes])
  const seen = useRef<{
    w: number
    h: number
    key: string
    sel: string | null
    selAt: number
  } | null>(null)
  const boundsKey = `${bx}|${by}|${bw}|${bh}`
  useEffect(() => {
    if (!ready || paneW <= 0 || paneH <= 0 || bw <= 0 || bh <= 0) return
    const prev = seen.current
    const now = Date.now()
    const selChanged = prev !== null && prev.sel !== selectedId
    seen.current = {
      w: paneW,
      h: paneH,
      key: boundsKey,
      sel: selectedId,
      selAt: selChanged ? now : (prev?.selAt ?? 0),
    }
    if (!prev || prev.key !== boundsKey) {
      fit(0)
      return
    }
    let vp = getViewport()
    let moved = false
    let animate = false
    if (prev.w !== paneW || prev.h !== paneH) {
      vp = recentre(
        vp,
        { width: prev.w, height: prev.h },
        { width: paneW, height: paneH }
      )
      moved = true
    }
    const node = selectedId
      ? nodesRef.current.find((n) => n.id === selectedId)
      : undefined
    if (node && (selChanged || now - seen.current.selAt < REVEAL_WINDOW_MS)) {
      const next = revealRect(
        vp,
        {
          x: node.position.x,
          y: node.position.y,
          width: node.width ?? CARD_W,
          height: node.height ?? 0,
        },
        { width: paneW, height: paneH },
        REVEAL_MARGIN
      )
      if (next) {
        vp = next
        moved = true
        animate = true
      }
    }
    if (moved) void setViewport(vp, { duration: animate ? REVEAL_MS : 0 })
  }, [
    ready,
    paneW,
    paneH,
    boundsKey,
    bw,
    bh,
    selectedId,
    fit,
    getViewport,
    setViewport,
  ])

  const hover = useMemo(
    () => ({ hovered, setHovered, selected: selectedId }),
    [hovered, selectedId]
  )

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
          onPaneClick={
            onPaneClick
              ? (e) => {
                  // A click on a card is the card's own; only the empty canvas counts.
                  if ((e.target as Element).closest(".react-flow__node")) return
                  onPaneClick()
                }
              : undefined
          }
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
          {onToggleFullscreen && (fullscreen || expandLabel) && (
            <ControlButton
              label={fullscreen ? t.exitFullscreen : (expandLabel ?? "")}
              onClick={onToggleFullscreen}
              data-flow-expand={fullscreen ? undefined : ""}
            >
              {fullscreen ? (
                <ShrinkIcon strokeWidth={1.5} />
              ) : (
                <ExpandIcon strokeWidth={1.5} />
              )}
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
 * Full screen covers the whole window (top bar, optional docked panel on the right).
 */
export function FlowMap({
  nodes,
  edges,
  ariaLabel,
  className,
  maxPerRow = 4,
  expandLabel,
  fullscreenTitle,
  fullscreenSubtitle,
  fullscreenAside,
  selectedId,
  onPaneClick,
  fullscreen,
  onFullscreenChange,
}: FlowMapProps) {
  const t = useMessages(flowMapMessages)
  const [innerOpen, setInnerOpen] = useState(false)
  const controlled = fullscreen !== undefined
  const open = controlled ? fullscreen : innerOpen
  const setOpen = (next: boolean) => {
    if (!controlled) setInnerOpen(next)
    onFullscreenChange?.(next)
  }
  const frameRef = useRef<HTMLDivElement>(null)
  const height = useMemo(() => {
    const { bounds } = layoutFlow(nodes, edges, { maxPerRow })
    return Math.min(
      MAX_HEIGHT,
      Math.max(MIN_HEIGHT, bounds.height + CANVAS_PAD * 2)
    )
  }, [nodes, edges, maxPerRow])
  const hasAside = fullscreenAside !== null && fullscreenAside !== undefined

  return (
    <>
      <div
        ref={frameRef}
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
            selectedId={selectedId}
            onPaneClick={onPaneClick}
            expandLabel={expandLabel}
            onToggleFullscreen={
              expandLabel || controlled ? () => setOpen(true) : undefined
            }
          />
        </ReactFlowProvider>
      </div>
      {(expandLabel || controlled) && (
        <Dialog open={open} onOpenChange={setOpen}>
          <DialogPortal>
            <DialogPrimitive.Content
              aria-describedby={undefined}
              className="fixed inset-0 z-50 flex flex-col bg-background text-sm text-foreground outline-none data-[state=open]:animate-in data-[state=open]:duration-[120ms] data-[state=open]:fade-in-0"
              onOpenAutoFocus={(e) => {
                // Focus the window itself, not the close button (it would show its tooltip).
                e.preventDefault()
                ;(e.currentTarget as HTMLElement).focus()
              }}
              onEscapeKeyDown={(e) => {
                // With a card open, Escape closes its panel first; the next one the window.
                if (hasAside && onPaneClick) {
                  e.preventDefault()
                  onPaneClick()
                }
              }}
              onCloseAutoFocus={(e) => {
                e.preventDefault()
                frameRef.current
                  ?.querySelector<HTMLElement>("[data-flow-expand]")
                  ?.focus()
              }}
            >
              <TooltipProvider delayDuration={300}>
                <div className="flex h-14 shrink-0 items-center gap-3 border-b border-gray-alpha-150 px-4">
                  <IconTile size="sm">
                    <WorkflowIcon aria-hidden />
                  </IconTile>
                  <div className="min-w-0">
                    <DialogPrimitive.Title className="truncate text-md leading-5 font-medium">
                      {fullscreenTitle ?? ariaLabel}
                    </DialogPrimitive.Title>
                    {fullscreenSubtitle && (
                      <div className="truncate text-[13px] leading-4 text-secondary">
                        {fullscreenSubtitle}
                      </div>
                    )}
                  </div>
                  <Tooltip>
                    <TooltipTrigger asChild>
                      <DialogPrimitive.Close asChild>
                        <Button
                          type="button"
                          variant="ghost"
                          size="icon"
                          className="ml-auto"
                          aria-label={t.closeFullscreen}
                        >
                          <XIcon strokeWidth={1.5} />
                        </Button>
                      </DialogPrimitive.Close>
                    </TooltipTrigger>
                    <TooltipContent>{t.closeFullscreen}</TooltipContent>
                  </Tooltip>
                </div>
              </TooltipProvider>
              <div className="flex min-h-0 flex-1">
                <div
                  role="group"
                  aria-label={ariaLabel}
                  className="relative min-w-0 flex-1 overflow-hidden bg-gray-alpha-50"
                >
                  <ReactFlowProvider>
                    <Canvas
                      nodes={nodes}
                      edges={edges}
                      maxPerRow={maxPerRow}
                      selectedId={selectedId}
                      onPaneClick={onPaneClick}
                      expandLabel={expandLabel}
                      fullscreen
                      onToggleFullscreen={() => setOpen(false)}
                    />
                  </ReactFlowProvider>
                </div>
                {hasAside && (
                  <aside className="w-[400px] shrink-0 overflow-y-auto border-l border-gray-alpha-150 bg-background">
                    {fullscreenAside}
                  </aside>
                )}
              </div>
            </DialogPrimitive.Content>
          </DialogPortal>
        </Dialog>
      )}
    </>
  )
}
