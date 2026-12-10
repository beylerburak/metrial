import { CARD_W, GAP_Y } from "./constants"
import type { HandleAssignment } from "./layout"
import type { FlowEdge } from "./types"

/** Free space kept between a vertical channel and the cards of the rows it crosses. */
export const CHANNEL_CLEAR = 12
/** Distance between parallel lanes (horizontal) and channels (vertical). */
export const LANE_STEP = 8
/** Margin kept free at the top and bottom of a gap. */
export const LANE_MARGIN = 12
/** Minimum horizontal distance between two segments that share a lane. */
const LANE_SEGMENT_CLEAR = 8

/**
 * Where an edge runs, besides the handle positions (which the edge component reads
 * from React Flow). Adjacent rows: `(sx,sy) -> (sx,y1) -> (tx,y1) -> (tx,ty)`.
 * Otherwise (`cx` set): `(sx,sy) -> (sx,y1) -> (cx,y1) -> (cx,y2) -> (tx,y2) -> (tx,ty)`.
 */
export type EdgeRoute = {
  /** Lane y in the gap directly below the source's row. */
  y1: number
  /** Free vertical channel x; only when the target row is not the row right below. */
  cx?: number
  /** Lane y in the gap directly above the target's row (equals `y1` for adjacent rows). */
  y2: number
}

export type RouteRow = {
  y: number
  height: number
  /** Left x of every card in the row. */
  xs: number[]
}

export type RoutingInput = {
  /** Valid edges (known, non-self). */
  edges: FlowEdge[]
  rows: RouteRow[]
  rowOf: Map<string, number>
  positions: Map<string, { x: number; y: number }>
  handles: HandleAssignment
  /** Left x of the cards in the isolated column; they block every row. */
  isolatedXs: number[]
}

export type RoutingResult = {
  routes: EdgeRoute[]
  /** Extent of everything the routes use beyond the cards. */
  extent: { minX: number; maxX: number; minY: number; maxY: number }
}

type Interval = [number, number]

/** Handle x, exactly where `flow-card.tsx` puts it. */
export function handleX(cardX: number, index: number, count: number): number {
  return cardX + ((index + 1) / (count + 1)) * CARD_W
}

function freeIntervals(occupied: Interval[]): Interval[] {
  const sorted = [...occupied].sort((a, b) => a[0] - b[0] || a[1] - b[1])
  const merged: Interval[] = []
  for (const iv of sorted) {
    const last = merged[merged.length - 1]
    if (last && iv[0] < last[1]) last[1] = Math.max(last[1], iv[1])
    else merged.push([iv[0], iv[1]])
  }
  const free: Interval[] = []
  let from = -Infinity
  for (const [a, b] of merged) {
    if (a >= from) free.push([from, a])
    from = Math.max(from, b)
  }
  free.push([from, Infinity])
  return free
}

type Item = {
  edge: number
  s: number
  t: number
  sx: number
  tx: number
  adjacent: boolean
  /** Gap indexes (gap g lies below row g; -1 is above the first row) the vertical spans. */
  span: Interval
  /** Rows the vertical crosses. */
  crossed: Interval
}

/** Picks a free x for every multi-row edge; `cx[i]` stays undefined for adjacent edges. */
function placeChannels(items: Item[], rows: RouteRow[], isolatedXs: number[]) {
  const cx = new Map<number, number>()
  const groups = new Map<string, Item[]>()
  for (const it of items) {
    if (it.adjacent) continue
    const key = `${it.crossed[0]}:${it.crossed[1]}`
    groups.set(key, [...(groups.get(key) ?? []), it])
  }
  const placed: { x: number; span: Interval }[] = []
  for (const members of groups.values()) {
    const { crossed, span } = members[0]
    const occupied: Interval[] = []
    for (let r = crossed[0]; r <= crossed[1]; r++) {
      for (const x of rows[r]?.xs ?? [])
        occupied.push([x - CHANNEL_CLEAR, x + CARD_W + CHANNEL_CLEAR])
    }
    for (const x of isolatedXs)
      occupied.push([x - CHANNEL_CLEAR, x + CARD_W + CHANNEL_CLEAR])
    for (const p of placed) {
      if (p.span[0] <= span[1] && span[0] <= p.span[1])
        occupied.push([p.x - LANE_STEP, p.x + LANE_STEP])
    }
    const sorted = [...members].sort(
      (a, b) => a.sx + a.tx - (b.sx + b.tx) || a.edge - b.edge
    )
    const n = sorted.length
    const half = ((n - 1) * LANE_STEP) / 2
    const mid = sorted.reduce((sum, it) => sum + (it.sx + it.tx) / 2, 0) / n
    let best = 0
    let bestDist = Infinity
    for (const [a, b] of freeIntervals(occupied)) {
      const lo = a + half
      const hi = b - half
      if (lo > hi) continue
      const c = Math.min(Math.max(mid, lo), hi)
      const d = Math.abs(c - mid)
      if (d < bestDist) {
        best = c
        bestDist = d
      }
    }
    sorted.forEach((it, i) => {
      const x = best + (i - (n - 1) / 2) * LANE_STEP
      cx.set(it.edge, x)
      placed.push({ x, span })
    })
  }
  return cx
}

type Segment = { edge: number; end: "y1" | "y2"; l: number; r: number }

/**
 * Routing for every edge: lanes in the gaps, free channels for the multi-row verticals.
 * Pure and deterministic.
 */
export function routeEdges(input: RoutingInput): RoutingResult {
  const { edges, rows, rowOf, positions, handles, isolatedXs } = input
  const extent = {
    minX: Infinity,
    maxX: -Infinity,
    minY: Infinity,
    maxY: -Infinity,
  }

  const items: Item[] = edges.map((e, i) => {
    const s = rowOf.get(e.from) ?? 0
    const t = rowOf.get(e.to) ?? 0
    const from = positions.get(e.from) ?? { x: 0, y: 0 }
    const to = positions.get(e.to) ?? { x: 0, y: 0 }
    const adjacent = t === s + 1
    const down = t > s + 1
    return {
      edge: i,
      s,
      t,
      sx: handleX(
        from.x,
        handles.sourceIndex[i] ?? 0,
        handles.outCount.get(e.from) ?? 1
      ),
      tx: handleX(
        to.x,
        handles.targetIndex[i] ?? 0,
        handles.inCount.get(e.to) ?? 1
      ),
      adjacent,
      span: down ? [s, t - 1] : [t - 1, s],
      crossed: down ? [s + 1, t - 1] : [t, s],
    }
  })

  const cx = placeChannels(items, rows, isolatedXs)

  // Horizontal segments per gap (-1 = above the first row).
  const byGap = new Map<number, Segment[]>()
  const add = (gap: number, seg: Segment) =>
    byGap.set(gap, [...(byGap.get(gap) ?? []), seg])
  for (const it of items) {
    const c = cx.get(it.edge)
    if (c === undefined) {
      add(it.s, {
        edge: it.edge,
        end: "y1",
        l: Math.min(it.sx, it.tx),
        r: Math.max(it.sx, it.tx),
      })
    } else {
      add(it.s, {
        edge: it.edge,
        end: "y1",
        l: Math.min(it.sx, c),
        r: Math.max(it.sx, c),
      })
      add(it.t - 1, {
        edge: it.edge,
        end: "y2",
        l: Math.min(it.tx, c),
        r: Math.max(it.tx, c),
      })
    }
  }

  const y1 = new Array<number>(edges.length).fill(0)
  const y2 = new Array<number>(edges.length).fill(0)
  for (const [gap, segments] of byGap) {
    const top =
      gap < 0 ? (rows[0]?.y ?? 0) - GAP_Y : rows[gap].y + rows[gap].height
    const bottom = gap + 1 < rows.length ? rows[gap + 1].y : top + GAP_Y
    const centre = (top + bottom) / 2

    const sorted = [...segments].sort(
      (a, b) => a.l - b.l || a.r - b.r || a.edge - b.edge
    )
    const laneEnds: number[] = []
    const laneOf = new Map<Segment, number>()
    for (const seg of sorted) {
      if (seg.r - seg.l < 0.5) {
        laneOf.set(seg, -1) // straight, no horizontal run: needs no lane
        continue
      }
      let lane = laneEnds.findIndex((end) => end + LANE_SEGMENT_CLEAR <= seg.l)
      if (lane < 0) {
        lane = laneEnds.length
        laneEnds.push(seg.r)
      } else laneEnds[lane] = seg.r
      laneOf.set(seg, lane)
    }
    const count = laneEnds.length
    const usable = Math.max(0, bottom - top - LANE_MARGIN * 2)
    const step = count > 1 ? Math.min(LANE_STEP, usable / (count - 1)) : 0
    for (const seg of sorted) {
      const lane = laneOf.get(seg) ?? -1
      const y = lane < 0 ? centre : centre + (lane - (count - 1) / 2) * step
      if (seg.end === "y1") y1[seg.edge] = y
      else y2[seg.edge] = y
      if (lane >= 0) {
        extent.minY = Math.min(extent.minY, y)
        extent.maxY = Math.max(extent.maxY, y)
      }
    }
  }

  const routes: EdgeRoute[] = items.map((it) => {
    const c = cx.get(it.edge)
    if (c === undefined) return { y1: y1[it.edge], y2: y1[it.edge] }
    extent.minX = Math.min(extent.minX, c)
    extent.maxX = Math.max(extent.maxX, c)
    return { y1: y1[it.edge], cx: c, y2: y2[it.edge] }
  })
  return { routes, extent }
}
