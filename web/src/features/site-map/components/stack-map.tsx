import { FlowMap } from "@/components/shared/flow-map"
import { SectionCard } from "@/components/shared/section-card"
import { appsMessages } from "@/features/apps"
import { useMessages } from "@/i18n"

import { useSiteMap } from "../hooks/use-site-map"
import { toFlow } from "../lib/to-flow"
import { siteMapMessages } from "../messages"
import { MapBody } from "./map-body"

/** Map of one stack: its services and everything wired to them. */
export function StackMap({
  subscriptionId,
  stackId,
}: {
  subscriptionId: number
  stackId: number
}) {
  const t = useMessages(siteMapMessages)
  const apps = useMessages(appsMessages)
  const query = useSiteMap(subscriptionId)

  return (
    <SectionCard title={t.stackTitle} as="div" variant="bare">
      <MapBody query={query}>
        {(map) => {
          const services = new Set(
            map.nodes
              .filter((n) => n.kind === "service" && n.stack?.id === stackId)
              .map((n) => n.id)
          )
          if (services.size === 0) return null
          const ids = new Set(services)
          for (const e of map.edges) {
            if (services.has(e.from) || services.has(e.to)) {
              ids.add(e.from)
              ids.add(e.to)
            }
          }
          const sub = {
            ...map,
            nodes: map.nodes.filter((n) => ids.has(n.id)),
            edges: map.edges.filter((e) => ids.has(e.from) && ids.has(e.to)),
          }
          const name = map.nodes.find((n) => services.has(n.id))?.stack?.name
          return (
            <FlowMap
              {...toFlow(sub, { t, apps })}
              ariaLabel={t.ariaLabel(name ?? t.stackTitle)}
              maxPerRow={2}
              expandLabel={t.expand}
              fullscreenTitle={name ?? t.stackTitle}
            />
          )
        }}
      </MapBody>
    </SectionCard>
  )
}
