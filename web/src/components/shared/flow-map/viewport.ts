/** Pure viewport math for the flow map (React Flow's `{ x, y, zoom }`: graph -> screen). */

export type Viewport = { x: number; y: number; zoom: number }
export type Size = { width: number; height: number }
export type Rect = { x: number; y: number; width: number; height: number }

/** Keeps the graph point at the pane centre fixed when the pane changes size. */
export function recentre(vp: Viewport, from: Size, to: Size): Viewport {
  const cx = (from.width / 2 - vp.x) / vp.zoom
  const cy = (from.height / 2 - vp.y) / vp.zoom
  return {
    zoom: vp.zoom,
    x: to.width / 2 - cx * vp.zoom,
    y: to.height / 2 - cy * vp.zoom,
  }
}

function shiftAxis(
  start: number,
  size: number,
  pane: number,
  margin: number
): number {
  // Larger than the pane (with margins): centre it.
  if (size + margin * 2 > pane) return (pane - size) / 2 - start
  if (start < margin) return margin - start
  if (start + size > pane - margin) return pane - margin - (start + size)
  return 0
}

/**
 * The smallest pan that brings `rect` (graph coordinates) fully into the pane with
 * `margin` px around it; `null` when it is already visible. Zoom is kept.
 */
export function revealRect(
  vp: Viewport,
  rect: Rect,
  pane: Size,
  margin: number
): Viewport | null {
  const dx = shiftAxis(
    rect.x * vp.zoom + vp.x,
    rect.width * vp.zoom,
    pane.width,
    margin
  )
  const dy = shiftAxis(
    rect.y * vp.zoom + vp.y,
    rect.height * vp.zoom,
    pane.height,
    margin
  )
  if (Math.abs(dx) < 0.5 && Math.abs(dy) < 0.5) return null
  return { zoom: vp.zoom, x: vp.x + dx, y: vp.y + dy }
}
