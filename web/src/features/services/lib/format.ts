/** `4d 14h`, `3h 5m`, `12m`. */
export function formatUptime(
  seconds: number,
  units: { d: string; h: string; m: string }
): string {
  const d = Math.floor(seconds / 86_400)
  const h = Math.floor((seconds % 86_400) / 3_600)
  const m = Math.floor((seconds % 3_600) / 60)
  if (d > 0) return `${d}${units.d} ${h}${units.h}`
  if (h > 0) return `${h}${units.h} ${m}${units.m}`
  return `${m}${units.m}`
}
