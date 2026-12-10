import {
  CARD_W,
  GAP_X,
  GAP_Y,
  ISOLATED_GAP_X,
  ISOLATED_GAP_Y,
  cardHeight,
} from "./constants"
import { routeEdges, type EdgeRoute, type RouteRow } from "./routing"
import type { FlowEdge, FlowNode } from "./types"

export type FlowLayout = {
  positions: Map<string, { x: number; y: number }>
  /** Extent of the cards. */
  width: number
  height: number
  /** Extent of cards and routed lines (channels / lanes can sit outside the cards). */
  bounds: { x: number; y: number; width: number; height: number }
  /** Handle indexes per valid edge (see `assignHandles`). */
  handles: HandleAssignment
  /** Routing per valid edge (same index as `handles`); see `EdgeRoute`. */
  routes: EdgeRoute[]
}

type LayoutOpts = { maxPerRow?: number }

function validEdges(nodes: FlowNode[], edges: FlowEdge[]): FlowEdge[] {
  const ids = new Set(nodes.map((n) => n.id))
  return edges.filter(
    (e) => e.from !== e.to && ids.has(e.from) && ids.has(e.to)
  )
}

/** DFS in node input order; returns the indexes (into `edges`) of back edges. */
function findBackEdges(nodes: FlowNode[], edges: FlowEdge[]): Set<number> {
  const out = new Map<string, number[]>()
  edges.forEach((e, i) => {
    const list = out.get(e.from) ?? []
    list.push(i)
    out.set(e.from, list)
  })
  const state = new Map<string, 0 | 1 | 2>() // 1 = on stack, 2 = done
  const back = new Set<number>()
  const visit = (id: string) => {
    state.set(id, 1)
    for (const i of out.get(id) ?? []) {
      const to = edges[i].to
      const s = state.get(to) ?? 0
      if (s === 1) back.add(i)
      else if (s === 0) visit(to)
    }
    state.set(id, 2)
  }
  for (const n of nodes) if (!state.get(n.id)) visit(n.id)
  return back
}

/** Longest-path rank per connected node (cycles broken, pins applied). */
function assignRanks(
  nodes: FlowNode[],
  edges: FlowEdge[],
  connected: Set<string>
): Map<string, number> {
  const byId = new Map(nodes.map((n) => [n.id, n]))
  const back = findBackEdges(nodes, edges)
  const preds = new Map<string, string[]>()
  edges.forEach((e, i) => {
    if (back.has(i)) return
    // Pinned ends do not take part in ranking: top nodes stay at 0, bottom nodes
    // are placed after everything else.
    if (byId.get(e.to)?.rank === "top" || byId.get(e.to)?.rank === "bottom")
      return
    if (byId.get(e.from)?.rank === "bottom") return
    const list = preds.get(e.to) ?? []
    list.push(e.from)
    preds.set(e.to, list)
  })

  const ranks = new Map<string, number>()
  const resolve = (id: string): number => {
    const known = ranks.get(id)
    if (known !== undefined) return known
    let r = 0
    for (const p of preds.get(id) ?? []) r = Math.max(r, resolve(p) + 1)
    ranks.set(id, r)
    return r
  }
  for (const n of nodes) {
    if (!connected.has(n.id) || n.rank === "bottom") continue
    resolve(n.id)
  }
  let maxRank = -1
  for (const n of nodes) {
    if (connected.has(n.id) && n.rank !== "bottom") {
      maxRank = Math.max(maxRank, ranks.get(n.id) ?? 0)
    }
  }
  for (const n of nodes) {
    if (connected.has(n.id) && n.rank === "bottom") ranks.set(n.id, maxRank + 1)
  }
  return ranks
}

/** Barycenter sweeps over the layers; positions are normalised to 0..1 per layer. */
function orderLayers(layers: string[][], edges: FlowEdge[]): void {
  const preds = new Map<string, string[]>()
  const succs = new Map<string, string[]>()
  for (const e of edges) {
    preds.set(e.to, [...(preds.get(e.to) ?? []), e.from])
    succs.set(e.from, [...(succs.get(e.from) ?? []), e.to])
  }
  const pos = new Map<string, number>()
  const refresh = (layer: string[]) =>
    layer.forEach((id, i) => pos.set(id, (i + 0.5) / layer.length))
  layers.forEach(refresh)

  const sweep = (layer: string[], neighbours: Map<string, string[]>) => {
    const keyed = layer.map((id, i) => {
      const ns = (neighbours.get(id) ?? []).filter((n) => pos.has(n))
      const key = ns.length
        ? ns.reduce((sum, n) => sum + (pos.get(n) ?? 0), 0) / ns.length
        : (pos.get(id) ?? 0)
      return { id, key, i }
    })
    keyed.sort((a, b) => a.key - b.key || a.i - b.i)
    keyed.forEach((k, i) => (layer[i] = k.id))
    refresh(layer)
  }

  for (let pass = 0; pass < 4; pass++) {
    if (pass % 2 === 0) {
      for (let l = 1; l < layers.length; l++) sweep(layers[l], preds)
    } else {
      for (let l = layers.length - 2; l >= 0; l--) sweep(layers[l], succs)
    }
  }
}

function chunkRows(ids: string[], maxPerRow: number): string[][] {
  const rowCount = Math.max(1, Math.ceil(ids.length / maxPerRow))
  const perRow = Math.ceil(ids.length / rowCount)
  const rows: string[][] = []
  for (let i = 0; i < ids.length; i += perRow)
    rows.push(ids.slice(i, i + perRow))
  return rows
}

/** Cards that want exactly one straight line (see `refinePlacement`) weigh this much. */
const ALIGN_WEIGHT = 1000
/** Cards without a neighbour in the pass direction barely resist being moved. */
const FREE_WEIGHT = 0.25
const PLACEMENT_PASSES = 4

/**
 * Least-squares placement of one row: the left edges closest to `desired` (weighted)
 * that keep the order and at least `CARD_W + GAP_X` between neighbours. Pool adjacent
 * violators on `desired_i - i * step`: a block of cards that wants the same spot is
 * centred on the weighted mean of its desires. Results are whole pixels (`step` is an
 * integer, so rounding keeps the spacing).
 */
function placeRow(desired: number[], weights: number[]): number[] {
  const step = CARD_W + GAP_X
  const blocks: { wy: number; w: number; n: number }[] = []
  desired.forEach((d, i) => {
    blocks.push({ wy: weights[i] * (d - i * step), w: weights[i], n: 1 })
    while (blocks.length > 1) {
      const cur = blocks[blocks.length - 1]
      const prev = blocks[blocks.length - 2]
      if (prev.wy / prev.w <= cur.wy / cur.w) break
      blocks.splice(blocks.length - 2, 2, {
        wy: prev.wy + cur.wy,
        w: prev.w + cur.w,
        n: prev.n + cur.n,
      })
    }
  })
  const out: number[] = []
  for (const b of blocks) {
    const mean = b.wy / b.w
    for (let k = 0; k < b.n; k++) out.push(Math.round(mean + out.length * step))
  }
  return out
}

/**
 * Horizontal coordinate assignment: starts from centred rows (`x`, left edges, mutated)
 * and pulls every card towards the mean centre of its neighbours, down then up, a few
 * times. A card whose only neighbour in the pass direction has no other neighbour in the
 * card's row gets a heavy weight, so the two line up in a straight vertical line.
 * Rows made of top-pinned entry points are not moved by the passes; they stay compact
 * and are centred over the rest of the graph after every pass.
 */
function refinePlacement(
  graphRows: string[][],
  rowOf: Map<string, number>,
  edges: FlowEdge[],
  pinnedTop: Set<string>,
  x: Map<string, number>
): void {
  const adj = new Map<string, Set<string>>()
  const link = (a: string, b: string) => {
    const set = adj.get(a) ?? new Set<string>()
    set.add(b)
    adj.set(a, set)
  }
  for (const e of edges) {
    link(e.from, e.to)
    link(e.to, e.from)
  }
  const pinnedRow = graphRows.map(
    (row) => row.length > 0 && row.every((id) => pinnedTop.has(id))
  )
  const centre = (id: string) => (x.get(id) ?? 0) + CARD_W / 2
  const neighbours = (id: string, row: number) =>
    [...(adj.get(id) ?? [])].filter((n) => rowOf.get(n) === row)

  const recentrePinned = () => {
    let lo = Infinity
    let hi = -Infinity
    graphRows.forEach((row, r) => {
      if (pinnedRow[r]) return
      for (const id of row) {
        lo = Math.min(lo, x.get(id) ?? 0)
        hi = Math.max(hi, (x.get(id) ?? 0) + CARD_W)
      }
    })
    if (lo > hi) return
    graphRows.forEach((row, r) => {
      if (!pinnedRow[r]) return
      const w = row.length * CARD_W + (row.length - 1) * GAP_X
      const x0 = Math.round((lo + hi) / 2 - w / 2)
      row.forEach((id, i) => x.set(id, x0 + i * (CARD_W + GAP_X)))
    })
  }

  const pass = (down: boolean) => {
    const rowsInOrder = graphRows.map((_, r) => r)
    if (!down) rowsInOrder.reverse()
    for (const r of rowsInOrder) {
      if (pinnedRow[r]) continue
      const row = graphRows[r]
      const adjacentRow = down ? r - 1 : r + 1
      const desired: number[] = []
      const weights: number[] = []
      for (const id of row) {
        const ns = [...(adj.get(id) ?? [])].filter((n) => {
          const nr = rowOf.get(n) ?? r
          return down ? nr < r : nr > r
        })
        if (ns.length === 0) {
          desired.push(centre(id) - CARD_W / 2)
          weights.push(FREE_WEIGHT)
          continue
        }
        const mean = ns.reduce((sum, n) => sum + centre(n), 0) / ns.length
        desired.push(mean - CARD_W / 2)
        const straight =
          ns.length === 1 &&
          rowOf.get(ns[0]) === adjacentRow &&
          neighbours(ns[0], r).length === 1
        weights.push(straight ? ALIGN_WEIGHT : ns.length)
      }
      placeRow(desired, weights).forEach((px, i) => x.set(row[i], px))
    }
    recentrePinned()
  }
  for (let i = 0; i < PLACEMENT_PASSES; i++) pass(i % 2 === 0)
}

/**
 * Pure layered layout: rank by longest path, order by barycenter sweeps, wrap wide ranks,
 * place every row near its neighbours (`refinePlacement`). Positions are top-left corners
 * of the cards.
 */
export function layoutFlow(
  nodes: FlowNode[],
  edges: FlowEdge[],
  opts: LayoutOpts = {}
): FlowLayout {
  const maxPerRow = Math.max(1, opts.maxPerRow ?? 4)
  const valid = validEdges(nodes, edges)
  const heights = new Map(
    nodes.map((n) => [n.id, cardHeight(n.footer?.length ?? 0)])
  )
  const rowWidth = (count: number) => count * CARD_W + (count - 1) * GAP_X
  const positions = new Map<string, { x: number; y: number }>()

  const connected = new Set<string>()
  for (const e of valid) {
    connected.add(e.from)
    connected.add(e.to)
  }
  // Pinned cards belong to the graph even without lines: an unused domain still stands with
  // the entry points on top, an unused database with the data at the bottom. Only unpinned,
  // unconnected cards (cron) go to the side column.
  for (const n of nodes) if (n.rank) connected.add(n.id)
  const isolated = nodes.filter((n) => !connected.has(n.id)).map((n) => n.id)

  // Rows of ids, top to bottom.
  let graphRows: string[][] = []
  if (connected.size > 0) {
    const ranks = assignRanks(nodes, valid, connected)
    const layers: string[][] = []
    for (const n of nodes) {
      if (!connected.has(n.id)) continue
      const r = ranks.get(n.id) ?? 0
      while (layers.length <= r) layers.push([])
      layers[r].push(n.id)
    }
    const nonEmpty = layers.filter((l) => l.length > 0)
    orderLayers(nonEmpty, valid)
    graphRows = nonEmpty.flatMap((l) => chunkRows(l, maxPerRow))
  } else {
    graphRows = chunkRows(isolated, maxPerRow)
  }

  // Start from rows centred on the widest one, then pull cards towards their neighbours.
  const initialWidest = Math.max(0, ...graphRows.map((r) => rowWidth(r.length)))
  const rowOf = new Map<string, number>()
  const px = new Map<string, number>()
  graphRows.forEach((row, ri) => {
    const x0 = Math.round((initialWidest - rowWidth(row.length)) / 2)
    row.forEach((id, i) => {
      px.set(id, x0 + i * (CARD_W + GAP_X))
      rowOf.set(id, ri)
    })
  })
  if (connected.size > 0) {
    const pinnedTop = new Set(
      nodes.filter((n) => n.rank === "top").map((n) => n.id)
    )
    refinePlacement(graphRows, rowOf, valid, pinnedTop, px)
  }
  let minX = Infinity
  let right = -Infinity
  for (const x of px.values()) {
    minX = Math.min(minX, x)
    right = Math.max(right, x + CARD_W)
  }
  if (px.size === 0) {
    minX = 0
    right = 0
  }
  const widest = right - minX

  let y = 0
  const rows: RouteRow[] = []
  graphRows.forEach((row, ri) => {
    const rowH = Math.max(...row.map((id) => heights.get(id) ?? 0))
    const xs = row.map((id) => (px.get(id) ?? 0) - minX)
    row.forEach((id, i) => positions.set(id, { x: xs[i], y }))
    rows.push({ y, height: rowH, xs })
    y += rowH + (ri < graphRows.length - 1 ? GAP_Y : 0)
  })
  let width = widest
  let height = y

  const isolatedXs: number[] = []
  if (connected.size > 0 && isolated.length > 0) {
    const x = widest + ISOLATED_GAP_X
    isolatedXs.push(x)
    let iy = 0
    for (const id of isolated) {
      positions.set(id, { x, y: iy })
      iy += (heights.get(id) ?? 0) + ISOLATED_GAP_Y
    }
    width = x + CARD_W
    height = Math.max(height, iy - ISOLATED_GAP_Y)
  }

  const handles = assignHandles(valid, positions)
  const { routes, extent } = routeEdges({
    edges: valid,
    rows,
    rowOf,
    positions,
    handles,
    isolatedXs,
  })
  const x0 = Math.min(0, extent.minX)
  const x1 = Math.max(width, extent.maxX)
  const y0 = Math.min(0, extent.minY)
  const y1 = Math.max(height, extent.maxY)
  return {
    positions,
    width,
    height,
    bounds: { x: x0, y: y0, width: x1 - x0, height: y1 - y0 },
    handles,
    routes,
  }
}

export type HandleAssignment = {
  /** Edge index (into the valid edge list) -> handle index on each end. */
  sourceIndex: number[]
  targetIndex: number[]
  outCount: Map<string, number>
  inCount: Map<string, number>
}

/**
 * Spreads arrows across the card edge: the neighbour that sits furthest left gets the
 * left-most handle. `edges` must already be filtered to known, non-self edges.
 */
export function assignHandles(
  edges: FlowEdge[],
  positions: Map<string, { x: number; y: number }>
): HandleAssignment {
  const cx = (id: string) => (positions.get(id)?.x ?? 0) + CARD_W / 2
  const sourceIndex = new Array<number>(edges.length).fill(0)
  const targetIndex = new Array<number>(edges.length).fill(0)
  const outCount = new Map<string, number>()
  const inCount = new Map<string, number>()

  const outgoing = new Map<string, number[]>()
  const incoming = new Map<string, number[]>()
  edges.forEach((e, i) => {
    outgoing.set(e.from, [...(outgoing.get(e.from) ?? []), i])
    incoming.set(e.to, [...(incoming.get(e.to) ?? []), i])
  })
  for (const [id, list] of outgoing) {
    const sorted = [...list].sort(
      (a, b) => cx(edges[a].to) - cx(edges[b].to) || a - b
    )
    sorted.forEach((edgeIdx, i) => (sourceIndex[edgeIdx] = i))
    outCount.set(id, list.length)
  }
  for (const [id, list] of incoming) {
    const sorted = [...list].sort(
      (a, b) => cx(edges[a].from) - cx(edges[b].from) || a - b
    )
    sorted.forEach((edgeIdx, i) => (targetIndex[edgeIdx] = i))
    inCount.set(id, list.length)
  }
  return { sourceIndex, targetIndex, outCount, inCount }
}

export { validEdges }
export type { EdgeRoute }
