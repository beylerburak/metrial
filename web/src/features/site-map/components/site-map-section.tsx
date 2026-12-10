import { useCallback, useMemo, useState } from "react"
import { useSearchParams } from "react-router"

import { DetailPeek } from "@/components/shared/detail-peek"
import { FlowMap } from "@/components/shared/flow-map"
import { SectionCard } from "@/components/shared/section-card"
import { appsMessages } from "@/features/apps"
import { useMessages } from "@/i18n"

import { useSiteMap } from "../hooks/use-site-map"
import { describeNode } from "../lib/describe"
import { pageOf } from "../lib/pages"
import { foldMap, toFlow } from "../lib/to-flow"
import { siteMapMessages } from "../messages"
import type { MapNode, SiteMap } from "../types"
import { InspectorPeeks, type PeekState } from "./inspector-peeks"
import { MapBody } from "./map-body"
import type { InspectorPanel } from "./node-actions"
import {
  InspectorBody,
  InspectorHeader,
  type InspectorProps,
} from "./node-inspector"

type Props = {
  subscriptionId: number
  /** The subscription's home directory (the runtime form needs it). */
  home: string
  suspended?: boolean
}

/**
 * The Overview map with its inspector: a click selects a card and its details open inside the
 * view (a peek inline, a docked panel in full screen); going to a page is an explicit button.
 */
function SiteMapView({
  map,
  subscriptionId,
  home,
  suspended = false,
}: Props & { map: SiteMap }) {
  const t = useMessages(siteMapMessages)
  const apps = useMessages(appsMessages)
  const [, setSearch] = useSearchParams()
  const [selected, setSelected] = useState<string | null>(null)
  const [full, setFull] = useState(false)
  const [peeks, setPeeks] = useState<PeekState | null>(null)

  const fold = useMemo(() => foldMap(map), [map])
  const select = useCallback((node: MapNode) => () => setSelected(node.id), [])
  const flow = useMemo(
    () => toFlow(map, { t, apps, select }),
    [map, t, apps, select]
  )

  // A card that left the map (a refetch) simply is no selection any more.
  const node =
    selected && !fold.folded.has(selected)
      ? map.nodes.find((n) => n.id === selected)
      : undefined
  const main = map.nodes.find((n) => n.kind === "domain")?.name

  const leave = (target: MapNode) => {
    setFull(false)
    setSelected(null)
    setSearch(pageOf(target), { replace: true })
  }
  const openPanel = (panel: InspectorPanel) =>
    setPeeks((p) => ({
      panel,
      open: true,
      generation: (p?.generation ?? 0) + 1,
    }))

  const inspector: InspectorProps | null = node
    ? {
        map,
        fold,
        node,
        info: describeNode(node, map, fold.uses.get(node.id) ?? 0, { t, apps }),
        t,
        apps,
        subscriptionId,
        suspended,
        onSelect: (id) => setSelected(fold.folded.get(id) ?? id),
        onOpenPage: () => leave(node),
        onPanel: openPanel,
      }
    : null

  return (
    <>
      <FlowMap
        {...flow}
        ariaLabel={t.ariaLabel(main ?? t.title)}
        expandLabel={t.expand}
        fullscreenTitle={main ?? t.title}
        fullscreenSubtitle={t.title}
        selectedId={node?.id ?? null}
        onPaneClick={() => setSelected(null)}
        fullscreen={full}
        onFullscreenChange={(next) => {
          setFull(next)
          // Leaving full screen would otherwise pop the peek open on the same card.
          if (!next) setSelected(null)
        }}
        fullscreenAside={
          inspector ? (
            <>
              <InspectorHeader
                info={inspector.info}
                onClose={() => setSelected(null)}
              />
              <InspectorBody {...inspector} />
            </>
          ) : null
        }
      />
      {inspector && (
        <DetailPeek
          open={!full}
          onOpenChange={(next) => (next ? null : setSelected(null))}
          icon={inspector.info.icon as React.ReactElement}
          title={inspector.info.title}
          description={inspector.info.subtitle ?? ""}
        >
          <InspectorBody {...inspector} statusLine padded={false} />
        </DetailPeek>
      )}
      {peeks && (
        <InspectorPeeks
          subscriptionId={subscriptionId}
          home={home}
          state={peeks}
          onClose={() => setPeeks((p) => p && { ...p, open: false })}
        />
      )}
    </>
  )
}

/** The subscription Overview map: sites on top, apps and services in the middle, data below. */
export function SiteMapSection(props: Props) {
  const t = useMessages(siteMapMessages)
  const query = useSiteMap(props.subscriptionId)

  return (
    <SectionCard
      title={t.title}
      description={t.description}
      as="div"
      variant="bare"
    >
      <MapBody query={query}>
        {(map) => <SiteMapView map={map} {...props} />}
      </MapBody>
    </SectionCard>
  )
}
