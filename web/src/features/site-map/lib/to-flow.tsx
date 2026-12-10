import {
  CornerUpRightIcon,
  EllipsisIcon,
  HardDriveIcon,
  Link2Icon,
} from "lucide-react"

import type { FlowEdge, FlowNode } from "@/components/shared/flow-map"

import type { MapNode, SiteMap } from "../types"
import { describeNode, type AppsT, type T } from "./describe"

type Footer = NonNullable<FlowNode["footer"]>

const MAX_FOOTER = 3

export type ToFlowOptions = {
  t: T
  apps: AppsT
  /** Builds the click handler of a node (omit for a read-only map). */
  select?: (node: MapNode) => (() => void) | undefined
}

function capFooter(rows: Footer, t: T): Footer {
  if (rows.length <= MAX_FOOTER) return rows
  return [
    ...rows.slice(0, MAX_FOOTER - 1),
    { icon: EllipsisIcon, label: t.more(rows.length - (MAX_FOOTER - 1)) },
  ]
}

function serviceFooter(
  footer: Footer,
  node: MapNode,
  t: T
): Footer | undefined {
  const rows = [
    ...footer,
    ...node.volumes.map((v) => ({ icon: HardDriveIcon, label: v })),
  ]
  return rows.length ? capFooter(rows, t) : undefined
}

/** What the map folds away, and how many cards use each one. */
export type Fold = {
  /** Aliases and internal redirects: their id -> the domain they fold into. */
  folded: Map<string, string>
  footers: Map<string, Footer>
  /** Edges between the cards that stay. */
  kept: SiteMap["edges"]
  /** Incoming `uses` edges per card. */
  uses: Map<string, number>
}

/** Aliases and internal redirects fold into their target domain's footer rows. */
export function foldMap(map: SiteMap): Fold {
  const byId = new Map(map.nodes.map((n) => [n.id, n]))
  const folded = new Map<string, string>()
  const footers = new Map<string, Footer>()
  const addFooter = (id: string, row: Footer[number]) =>
    footers.set(id, [...(footers.get(id) ?? []), row])

  for (const e of map.edges) {
    const source = byId.get(e.from)
    if (!source || !byId.has(e.to)) continue
    if (e.kind === "alias") {
      folded.set(e.from, e.to)
      addFooter(e.to, { icon: Link2Icon, label: source.name })
    } else if (e.kind === "redirect") {
      folded.set(e.from, e.to)
      const code = source.redirect?.code
      addFooter(e.to, {
        icon: CornerUpRightIcon,
        label: code ? `${source.name} · ${code}` : source.name,
      })
    }
  }

  const kept = map.edges.filter(
    (e) =>
      e.kind !== "alias" &&
      e.kind !== "redirect" &&
      !folded.has(e.from) &&
      !folded.has(e.to)
  )
  const uses = new Map<string, number>()
  for (const e of kept) {
    if (e.kind === "uses") uses.set(e.to, (uses.get(e.to) ?? 0) + 1)
  }
  return { folded, footers, kept, uses }
}

function toNode(
  node: MapNode,
  map: SiteMap,
  fold: Fold,
  { t, apps, select }: ToFlowOptions
): FlowNode {
  const info = describeNode(node, map, fold.uses.get(node.id) ?? 0, { t, apps })
  const footer = fold.footers.get(node.id) ?? []
  return {
    ...info,
    id: node.id,
    footer:
      node.kind === "service"
        ? serviceFooter(footer, node, t)
        : footer.length
          ? capFooter(footer, t)
          : undefined,
    onSelect: select?.(node),
  }
}

/** SiteMap -> cards and lines: aliases and internal redirects fold into their target. */
export function toFlow(
  map: SiteMap,
  options: ToFlowOptions
): { nodes: FlowNode[]; edges: FlowEdge[] } {
  const { t } = options
  const byId = new Map(map.nodes.map((n) => [n.id, n]))
  const fold = foldMap(map)
  const { folded, kept } = fold
  const incoming = new Set(kept.map((e) => e.to))

  const edges: FlowEdge[] = kept.map((e) => {
    if (e.kind === "route") {
      return {
        from: e.from,
        to: e.to,
        variant: "solid",
        label: e.path && e.path !== "/" ? e.path : undefined,
      }
    }
    if (e.kind === "uses") {
      return {
        from: e.from,
        to: e.to,
        variant: "dashed",
        title: e.via.length ? t.uses(e.via.join(", ")) : undefined,
      }
    }
    return { from: e.from, to: e.to, variant: "dotted" }
  })

  const nodes = map.nodes
    .filter((n) => !folded.has(n.id))
    .map((n) => {
      if ((n.kind === "app" || n.kind === "process") && !incoming.has(n.id)) {
        const site = `domain:${n.ref_id}`
        if (byId.has(site) && !folded.has(site)) {
          edges.push({ from: site, to: n.id, variant: "dotted" })
        }
      }
      return toNode(n, map, fold, options)
    })
  return { nodes, edges }
}
