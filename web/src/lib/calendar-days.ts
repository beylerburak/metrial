/*
 * Calendar days as `YYYY-MM-DD` strings (what the API stores), without time zones. Two of them
 * compare correctly as plain strings.
 */

export function toDay(year: number, month: number, day: number): string {
  const date = new Date(2000, 0, 1)
  date.setFullYear(year, month - 1, day)
  const pad = (n: number, size = 2) => String(n).padStart(size, "0")
  return `${pad(date.getFullYear(), 4)}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`
}

export function splitDay(day: string): [number, number, number] {
  const [y, m, d] = day.split("-").map(Number)
  return [y, m, d]
}

export function dayToDate(day: string): Date {
  const [y, m, d] = splitDay(day)
  return new Date(y, m - 1, d)
}

export function addDays(day: string, count: number): string {
  const [y, m, d] = splitDay(day)
  return toDay(y, m, d + count)
}

/** The same day `count` months away, or that month's last day when it is shorter. */
export function addMonths(day: string, count: number): string {
  const [y, m, d] = splitDay(day)
  const [ty, tm] = splitDay(toDay(y, m + count, 1))
  const last = splitDay(toDay(ty, tm + 1, 0))[2]
  return toDay(ty, tm, Math.min(d, last))
}

/** 0 = Monday … 6 = Sunday. */
export function weekdayIndex(day: string): number {
  return (dayToDate(day).getDay() + 6) % 7
}

/** Six weeks from the Monday on or before the 1st, so the grid keeps its height. */
export function monthGrid(day: string): string[][] {
  const [y, m] = splitDay(day)
  const first = toDay(y, m, 1)
  const start = addDays(first, -weekdayIndex(first))
  return Array.from({ length: 6 }, (_, week) =>
    Array.from({ length: 7 }, (_, i) => addDays(start, week * 7 + i))
  )
}

function validDay(year: number, month: number, day: number): string | null {
  const y = year < 100 ? 2000 + year : year
  if (y < 1000 || y > 9999 || month < 1 || month > 12 || day < 1) return null
  const result = toDay(y, month, day)
  return splitDay(result)[1] === month ? result : null
}

/**
 * Reads a typed date: `2027-12-30`, `30.12.2027`, `30/12/27`, `30.12` (this year), and month names
 * in `intlLocale` ("30 Ara 2027", "Dec 30, 2027"). Dots mean day first; a slash follows the
 * locale, unless only the other order is a real date. Null when it is not a date.
 */
export function parseDay(text: string, intlLocale: string): string | null {
  const input = text.trim()
  const thisYear = new Date().getFullYear()

  const iso = /^(\d{4})[-./](\d{1,2})[-./](\d{1,2})$/.exec(input)
  if (iso) return validDay(+iso[1], +iso[2], +iso[3])

  const numeric =
    /^(\d{1,2})([-./ ])(\d{1,2})(?:[-./ ](\d{4}|\d{2}))?\.?$/.exec(input)
  if (numeric) {
    const [a, b] = [+numeric[1], +numeric[3]]
    const year = numeric[4] ? +numeric[4] : thisYear
    const dayFirst = validDay(year, b, a)
    const monthFirst = validDay(year, a, b)
    return numeric[2] === "/" && intlLocale === "en-US"
      ? (monthFirst ?? dayFirst)
      : (dayFirst ?? monthFirst)
  }

  const lower = (s: string) => s.toLocaleLowerCase(intlLocale)
  const name = /\p{L}+/u.exec(input)?.[0]
  const numbers = input.match(/\d+/g)?.map(Number) ?? []
  if (!name || name.length < 3 || numbers.length < 1 || numbers.length > 2)
    return null
  const long = new Intl.DateTimeFormat(intlLocale, { month: "long" })
  const month = Array.from({ length: 12 }, (_, i) =>
    lower(long.format(new Date(2000, i, 1)))
  ).findIndex((m) => m.startsWith(lower(name)))
  if (month < 0) return null
  return validDay(numbers[1] ?? thisYear, month + 1, numbers[0])
}
