/** Today as `YYYY-MM-DD` in the browser's time zone (for date inputs). */
export function todayString(): string {
  const now = new Date()
  const pad = (n: number) => String(n).padStart(2, "0")
  return `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`
}

/** Whole days from today until `day` (`YYYY-MM-DD`); negative once it has passed. */
export function daysUntil(day: string): number {
  const [y, m, d] = day.split("-").map(Number)
  const target = new Date(y, m - 1, d).getTime()
  const now = new Date()
  const today = new Date(
    now.getFullYear(),
    now.getMonth(),
    now.getDate()
  ).getTime()
  return Math.round((target - today) / 86_400_000)
}
