/**
 * Cron schedules in the browser: presets, parsing and a structured description that
 * `messages.ts` turns into text. Same rules as the server (`src/hosting/cron`), which stays
 * the authority on validity.
 */

export const PRESETS = [
  { key: "everyMinute", schedule: "* * * * *" },
  { key: "every5Minutes", schedule: "*/5 * * * *" },
  { key: "every15Minutes", schedule: "*/15 * * * *" },
  { key: "hourly", schedule: "0 * * * *" },
  { key: "daily", schedule: "0 3 * * *" },
  { key: "weekly", schedule: "0 3 * * 1" },
  { key: "monthly", schedule: "0 3 1 * *" },
] as const

export type PresetKey = (typeof PRESETS)[number]["key"] | "custom"

export function presetOf(schedule: string): PresetKey {
  const normalized = normalize(schedule)
  return PRESETS.find((p) => p.schedule === normalized)?.key ?? "custom"
}

export function normalize(schedule: string): string {
  return schedule.trim().split(/\s+/).join(" ")
}

const ALIASES: Record<string, string> = {
  "@yearly": "0 0 1 1 *",
  "@annually": "0 0 1 1 *",
  "@monthly": "0 0 1 * *",
  "@weekly": "0 0 * * 0",
  "@daily": "0 0 * * *",
  "@midnight": "0 0 * * *",
  "@hourly": "0 * * * *",
}

const DOW_NAMES = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"]
const MONTH_NAMES = [
  "jan",
  "feb",
  "mar",
  "apr",
  "may",
  "jun",
  "jul",
  "aug",
  "sep",
  "oct",
  "nov",
  "dec",
]

type Field = { values: number[]; all: boolean }

function value(s: string, base: number, names: string[]): number | null {
  const i = names.indexOf(s.toLowerCase())
  if (i >= 0) return i + base
  return /^\d{1,2}$/.test(s) ? Number(s) : null
}

function field(
  src: string,
  min: number,
  max: number,
  names: string[] = []
): Field | null {
  const starMax = max === 7 ? 6 : max
  const set = new Set<number>()
  for (const item of src.split(",")) {
    const [range, stepText] = item.split("/")
    if (item.split("/").length > 2) return null
    const step = stepText === undefined ? 1 : Number(stepText)
    if (!Number.isInteger(step) || step < 1 || step > max) return null
    if (stepText !== undefined && !/^\d+$/.test(stepText)) return null
    let lo: number | null
    let hi: number | null
    if (range === "*") {
      lo = min
      hi = starMax
    } else if (range.includes("-")) {
      const [a, b, ...rest] = range.split("-")
      if (rest.length) return null
      lo = value(a, min, names)
      hi = value(b, min, names)
    } else {
      lo = value(range, min, names)
      hi = step > 1 ? starMax : lo
    }
    if (lo === null || hi === null || lo < min || hi > max || lo > hi) {
      return null
    }
    for (let v = lo; v <= hi; v += step) set.add(v)
  }
  const values = [...set].sort((a, b) => a - b)
  return { values, all: values.length === starMax - min + 1 }
}

export type Fields = {
  minute: Field
  hour: Field
  dom: Field
  month: Field
  dow: Field
}

/** The expanded fields, or `null` for an invalid schedule. */
export function parseSchedule(schedule: string): Fields | null {
  const expr = normalize(schedule)
  const expanded = ALIASES[expr] ?? expr
  const parts = expanded.split(" ")
  if (parts.length !== 5) return null
  const minute = field(parts[0], 0, 59)
  const hour = field(parts[1], 0, 23)
  const dom = field(parts[2], 1, 31)
  const month = field(parts[3], 1, 12, MONTH_NAMES)
  const dow = field(parts[4], 0, 7, DOW_NAMES)
  if (!minute || !hour || !dom || !month || !dow) return null
  const days = new Set(dow.values.map((d) => (d === 7 ? 0 : d)))
  const dowValues = [...days].sort((a, b) => a - b)
  return {
    minute,
    hour,
    dom,
    month,
    dow: { values: dowValues, all: dowValues.length === 7 },
  }
}

/** `n` when the values are min, min+n, ... over the whole range (`*\/n`). */
function step(f: Field, min: number, max: number): number | null {
  const v = f.values
  if (v.length < 2 || v[0] !== min) return null
  const n = v[1] - v[0]
  const regular = v.every((x, i) => i === 0 || x - v[i - 1] === n)
  return regular && v[v.length - 1] + n > max ? n : null
}

const single = (f: Field) => (f.values.length === 1 ? f.values[0] : null)
const pad = (n: number) => String(n).padStart(2, "0")

/** Structured description; `messages.describe` renders it per locale. */
export type Description = {
  /** How often within a day, when the schedule repeats more than daily. */
  repeat:
    | { kind: "minute" }
    | { kind: "minutes"; n: number }
    | { kind: "hourly"; minute: string }
    | { kind: "hours"; n: number; minute: string }
    | null
  /** Clock times (`03:00`) when the schedule runs at fixed times. */
  times: string[] | null
  /** Otherwise: minutes (`null` = every minute) past hours (`null` = every hour). */
  minutes: number[] | null
  hours: number[] | null
  days:
    | { kind: "every" }
    | { kind: "weekdays" }
    | { kind: "weekends" }
    | { kind: "dow"; days: number[] }
    | { kind: "dom"; days: number[] }
    | { kind: "both"; dom: number[]; dow: number[] }
  /** Month numbers (1-12) when restricted. */
  months: number[] | null
}

const MAX_TIMES = 6

export function describeSchedule(schedule: string): Description | null {
  const f = parseSchedule(schedule)
  if (!f) return null
  const { minute: m, hour: h } = f
  let repeat: Description["repeat"] = null
  const minuteStep = step(m, 0, 59)
  const hourStep = step(h, 0, 23)
  const oneMinute = single(m)
  if (m.all && h.all) repeat = { kind: "minute" }
  else if (minuteStep !== null && h.all)
    repeat = { kind: "minutes", n: minuteStep }
  else if (oneMinute !== null && h.all)
    repeat = { kind: "hourly", minute: pad(oneMinute) }
  else if (oneMinute !== null && hourStep !== null)
    repeat = { kind: "hours", n: hourStep, minute: pad(oneMinute) }

  let times: string[] | null = null
  let minutes: number[] | null = null
  let hours: number[] | null = null
  if (!repeat) {
    if (oneMinute !== null && h.values.length <= MAX_TIMES) {
      times = h.values.map((hour) => `${pad(hour)}:${pad(oneMinute)}`)
    } else {
      minutes = m.all ? null : m.values
      hours = h.all ? null : h.values
    }
  }

  const dowKind = (): Description["days"] => {
    const v = f.dow.values.join(",")
    if (v === "1,2,3,4,5") return { kind: "weekdays" }
    if (v === "0,6") return { kind: "weekends" }
    return { kind: "dow", days: f.dow.values }
  }
  let days: Description["days"]
  if (f.dom.all && f.dow.all) days = { kind: "every" }
  else if (f.dom.all) days = dowKind()
  else if (f.dow.all) days = { kind: "dom", days: f.dom.values }
  else days = { kind: "both", dom: f.dom.values, dow: f.dow.values }

  return {
    repeat,
    times,
    minutes,
    hours,
    days,
    months: f.month.all ? null : f.month.values,
  }
}
