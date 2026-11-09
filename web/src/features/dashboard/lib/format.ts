const UNITS = ["B", "KB", "MB", "GB", "TB"] as const

/** `22.5 GB` (base 1024, one decimal from MB up). */
export function formatBytes(bytes: number, locale: string): string {
  let value = bytes
  let unit = 0
  while (value >= 1024 && unit < UNITS.length - 1) {
    value /= 1024
    unit += 1
  }
  const digits = unit >= 2 && value < 100 ? 1 : 0
  return `${value.toLocaleString(locale, { maximumFractionDigits: digits })} ${UNITS[unit]}`
}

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

/** Share of `total` in percent, 0-100. */
export function percentOf(part: number, total: number): number {
  return total > 0 ? Math.min(100, Math.max(0, (part / total) * 100)) : 0
}

export type Level = "normal" | "high" | "full"

/** Meter severity: 70% and up is high, 90% and up full. */
export function levelOf(percent: number): Level {
  if (percent >= 90) return "full"
  if (percent >= 70) return "high"
  return "normal"
}
