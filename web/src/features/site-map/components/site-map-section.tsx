import { useMemo } from "react"
import { useSearchParams } from "react-router"

import { SectionCard } from "@/components/shared/section-card"
import { appsMessages } from "@/features/apps"
import { useMessages } from "@/i18n"

import { useSiteMap } from "../hooks/use-site-map"
import { toFlow } from "../lib/to-flow"
import { siteMapMessages } from "../messages"
import type { MapNode } from "../types"
import { MapBody } from "./map-body"

/** The subscription Overview map: sites on top, apps and services in the middle, data below. */
export function SiteMapSection({ subscriptionId }: { subscriptionId: number }) {
  const t = useMessages(siteMapMessages)
  const apps = useMessages(appsMessages)
  const query = useSiteMap(subscriptionId)
  const [, setSearch] = useSearchParams()

  const select = useMemo(() => {
    const go = (params: Record<string, string>) => () =>
      setSearch(params, { replace: true })
    return (node: MapNode) => {
      const ref = String(node.ref_id ?? "")
      switch (node.kind) {
        case "domain":
        case "redirect":
          return go({ tab: "domains" })
        case "app":
        case "process":
          return go({ tab: "domains", runtime: ref })
        case "service":
          return go({ tab: "domains", stack: ref })
        case "database":
          return go({ tab: "databases" })
        case "mail":
          return go({ tab: "mail" })
        case "cron":
          return go({ tab: "cron" })
      }
    }
  }, [setSearch])

  return (
    <SectionCard
      title={t.title}
      description={t.description}
      as="div"
      variant="bare"
    >
      <MapBody
        query={query}
        build={(map) => {
          const main = map.nodes.find((n) => n.kind === "domain")?.name
          return {
            ...toFlow(map, { t, apps, select }),
            ariaLabel: t.ariaLabel(main ?? t.title),
            expandLabel: t.expand,
            fullscreenTitle: main ?? t.title,
          }
        }}
      />
    </SectionCard>
  )
}
