export type Point = { x: number; y: number }

const EPS = 0.5

/**
 * SVG path through orthogonal `points` with rounded corners. The radius is clamped to
 * half of the shorter adjacent segment so short jogs never overshoot. Repeated and
 * collinear points are dropped.
 */
export function roundedPath(points: Point[], radius: number): string {
  const pts: Point[] = []
  for (const p of points) {
    const last = pts[pts.length - 1]
    if (!last || Math.abs(p.x - last.x) > EPS || Math.abs(p.y - last.y) > EPS)
      pts.push(p)
  }
  const corners = pts.filter((p, i) => {
    if (i === 0 || i === pts.length - 1) return true
    const a = pts[i - 1]
    const b = pts[i + 1]
    const cross = (p.x - a.x) * (b.y - p.y) - (p.y - a.y) * (b.x - p.x)
    return Math.abs(cross) > EPS
  })
  if (corners.length === 0) return ""
  let d = `M ${corners[0].x} ${corners[0].y}`
  for (let i = 1; i < corners.length - 1; i++) {
    const a = corners[i - 1]
    const c = corners[i]
    const b = corners[i + 1]
    const len1 = Math.hypot(c.x - a.x, c.y - a.y)
    const len2 = Math.hypot(b.x - c.x, b.y - c.y)
    const r = Math.min(radius, len1 / 2, len2 / 2)
    const inX = (c.x - a.x) / len1
    const inY = (c.y - a.y) / len1
    const outX = (b.x - c.x) / len2
    const outY = (b.y - c.y) / len2
    d += ` L ${c.x - inX * r} ${c.y - inY * r}`
    d += ` Q ${c.x} ${c.y} ${c.x + outX * r} ${c.y + outY * r}`
  }
  const end = corners[corners.length - 1]
  if (corners.length > 1) d += ` L ${end.x} ${end.y}`
  return d
}
