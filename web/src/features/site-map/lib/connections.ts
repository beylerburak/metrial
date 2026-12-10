import type { Fold } from "./to-flow"
import type { MapEdge, MapNode, SiteMap } from "../types"
import type { T } from "./describe"

export type ConnectionRow = {
  key: string
  /** The node behind the row, as it stands on the map (aliases resolve to their domain). */
  node: MapNode
  /** Where a click goes: `null` for rows that would only select the node itself. */
  targetId: string | null
  detail?: string
}

export type ConnectionGroup = {
  key:
    | "receives"
    | "uses"
    | "usedBy"
    | "alsoAnswers"
    | "redirectedHere"
    | "mail"
    | "site"
  rows: ConnectionRow[]
}

/**
 * What a node is wired to, read from the raw edges (aliases and redirects included, which
 * the cards fold away). Every group is left out when empty.
 */
export function connectionsOf(
  node: MapNode,
  map: SiteMap,
  fold: Fold,
  t: T["inspector"]
): ConnectionGroup[] {
  const byId = new Map(map.nodes.map((n) => [n.id, n]))
  const resolve = (id: string) => fold.folded.get(id) ?? id

  const row = (
    edge: MapEdge,
    otherId: string,
    index: number,
    detail: string | undefined,
    selectable: boolean
  ): ConnectionRow | null => {
    // A folded node stands for its target domain on the map; never list the node itself.
    const shown = byId.get(selectable ? resolve(otherId) : otherId)
    if (!shown || shown.id === node.id) return null
    return {
      key: `${edge.kind}-${index}`,
      node: shown,
      targetId: selectable ? shown.id : null,
      detail,
    }
  }

  const rows = (
    pick: (e: MapEdge) => string | null,
    detail: (e: MapEdge) => string | undefined,
    selectable = true
  ): ConnectionRow[] =>
    map.edges.flatMap((e, i) => {
      const other = pick(e)
      const made = other ? row(e, other, i, detail(e), selectable) : null
      return made ? [made] : []
    })

  // `via` names what proves a link; a compose `depends_on` reads as "starts after".
  const useDetail = (e: MapEdge) => {
    const via = e.via.map((v) => (v === "depends_on" ? t.startsAfter : v))
    if (via.length) return via.join(", ")
    return e.kind === "depends" ? t.startsAfter : undefined
  }
  const isUse = (e: MapEdge) => e.kind === "uses" || e.kind === "depends"

  const groups: ConnectionGroup[] = [
    {
      key: "receives",
      rows: rows(
        (e) => (e.kind === "route" && e.to === node.id ? e.from : null),
        (e) => (!e.path || e.path === "/" ? t.wholeSite : e.path)
      ),
    },
    {
      key: "uses",
      rows: rows(
        (e) => (isUse(e) && e.from === node.id ? e.to : null),
        useDetail
      ),
    },
    {
      key: "usedBy",
      rows: rows(
        (e) => (isUse(e) && e.to === node.id ? e.from : null),
        useDetail
      ),
    },
  ]

  if (node.kind === "domain") {
    groups.push(
      {
        key: "alsoAnswers",
        rows: rows(
          (e) => (e.kind === "alias" && e.to === node.id ? e.from : null),
          () => undefined,
          false
        ),
      },
      {
        key: "redirectedHere",
        rows: rows(
          (e) => (e.kind === "redirect" && e.to === node.id ? e.from : null),
          (e) => {
            const code = byId.get(e.from)?.redirect?.code
            return code ? String(code) : undefined
          },
          false
        ),
      },
      {
        key: "mail",
        rows: rows(
          (e) => (e.kind === "mail" && e.from === node.id ? e.to : null),
          () => undefined
        ),
      }
    )
  }

  if (node.kind === "app" || node.kind === "process" || node.kind === "mail") {
    const site = byId.get(`domain:${node.ref_id}`)
    const listed = groups[0].rows.some((r) => r.node.id === site?.id)
    if (site && !listed) {
      groups.push({
        key: "site",
        rows: [
          {
            key: "site",
            node: byId.get(resolve(site.id)) ?? site,
            targetId: resolve(site.id),
          },
        ],
      })
    }
  }

  return groups.filter((g) => g.rows.length > 0)
}
