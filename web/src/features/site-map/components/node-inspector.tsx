import { XIcon } from "lucide-react"
import { useMemo } from "react"

import { IconTile } from "@/components/shared/icon-tile"
import { Button } from "@/components/ui/button"
import { commonMessages, useMessages } from "@/i18n"
import { cn } from "@/lib/utils"

import { connectionsOf } from "../lib/connections"
import type { AppsT, NodeInfo, T } from "../lib/describe"
import { detailsOf } from "../lib/details"
import { openLabelOf } from "../lib/pages"
import type { Fold } from "../lib/to-flow"
import type { MapNode, SiteMap } from "../types"
import { NodeActions, type InspectorPanel } from "./node-actions"
import { NodeConnections } from "./node-connections"
import { NodeDetails } from "./node-details"
import { NodeStatusLine } from "./node-status-line"

export type InspectorProps = {
  map: SiteMap
  fold: Fold
  node: MapNode
  info: NodeInfo
  t: T
  apps: AppsT
  subscriptionId: number
  suspended: boolean
  /** Select another card (a row of Connections). */
  onSelect: (id: string) => void
  /** Leave the map for the page that manages this node. */
  onOpenPage: () => void
  onPanel: (panel: InspectorPanel) => void
}

/**
 * Header of the full-screen aside: icon tile, title, subtitle, close, then the status line.
 * (The inline peek brings DetailPeek's header and puts the status line first in its body.)
 */
export function InspectorHeader({
  info,
  onClose,
}: {
  info: NodeInfo
  onClose: () => void
}) {
  const common = useMessages(commonMessages)
  return (
    <div className="flex flex-col gap-3 border-b border-gray-alpha-150 px-5 pt-5 pb-4">
      <div className="flex items-center gap-3">
        <IconTile size="sm">{info.icon}</IconTile>
        <div className="flex min-w-0 flex-1 flex-col">
          <h2 className="truncate text-md leading-5 font-medium text-foreground">
            {info.title}
          </h2>
          {info.subtitle ? (
            <p className="truncate text-[13px] leading-4 text-secondary">
              {info.subtitle}
            </p>
          ) : null}
        </div>
        <Button
          type="button"
          variant="ghost"
          size="icon-sm"
          aria-label={common.close}
          onClick={onClose}
        >
          <XIcon strokeWidth={1.5} />
        </Button>
      </div>
      <NodeStatusLine info={info} />
    </div>
  )
}

/** Actions, connections and details of one card: the body of both inspector containers. */
export function InspectorBody({
  statusLine = false,
  padded = true,
  ...props
}: InspectorProps & {
  /** Start with the status line (the peek's header has none). */
  statusLine?: boolean
  /** `px-5 py-5` of the aside; the peek's own body already pads. */
  padded?: boolean
}) {
  const { map, fold, node, info, t, apps, onSelect } = props
  const groups = useMemo(
    () => connectionsOf(node, map, fold, t.inspector),
    [node, map, fold, t]
  )
  const rows = useMemo(() => detailsOf(node, t), [node, t])
  return (
    <div className={cn("flex flex-col gap-6", padded && "px-5 py-5")}>
      {statusLine ? <NodeStatusLine info={info} /> : null}
      <NodeActions
        node={node}
        t={t}
        subscriptionId={props.subscriptionId}
        suspended={props.suspended}
        onPanel={props.onPanel}
        openLabel={openLabelOf(node, t)}
        onOpenPage={props.onOpenPage}
      />
      <NodeConnections
        groups={groups}
        map={map}
        t={t}
        apps={apps}
        onSelect={onSelect}
      />
      <NodeDetails title={t.inspector.details} rows={rows} />
    </div>
  )
}
