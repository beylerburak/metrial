import { useEffect, useRef, useState, type KeyboardEvent } from "react"
import { ChevronLeftIcon, ChevronRightIcon } from "lucide-react"

import { Button } from "@/components/ui/button"
import { INTL_LOCALES, commonMessages, useLocale, useMessages } from "@/i18n"
import {
  addDays,
  addMonths,
  dayToDate,
  monthGrid,
  splitDay,
  toDay,
  weekdayIndex,
} from "@/lib/calendar-days"
import { todayString } from "@/lib/dates"
import { cn } from "@/lib/utils"

type CalendarProps = {
  /** Selected day, `YYYY-MM-DD`. */
  value?: string
  onSelect: (day: string) => void
  /** First and last day that can be picked. */
  min?: string
  max?: string
  className?: string
}

const cell =
  "flex cursor-pointer items-center justify-center rounded-lg text-xm tabular-nums outline-none transition-colors duration-75 hover:bg-menu-highlight focus-ring disabled:pointer-events-none disabled:opacity-30"
const selectedCell =
  "bg-foreground font-medium text-background hover:bg-foreground"

/**
 * One month of days, weeks from Monday. The title switches to the months of the year. Keyboard:
 * arrows, Home/End (week), Page Up/Down (month, with Shift the year), Enter.
 */
export function Calendar({
  value,
  onSelect,
  min,
  max,
  className,
}: CalendarProps) {
  const t = useMessages(commonMessages).date
  const intl = INTL_LOCALES[useLocale()]
  const today = todayString()
  const clamp = (day: string) =>
    min && day < min ? min : max && day > max ? max : day
  const [focused, setFocused] = useState(() => clamp(value || today))
  const [view, setView] = useState<"days" | "months">("days")
  const grid = useRef<HTMLDivElement>(null)
  const moveFocus = useRef(false)

  // A date typed in the field moves the calendar along.
  const [shown, setShown] = useState(value)
  if (value !== shown) {
    setShown(value)
    if (value) setFocused(clamp(value))
  }

  useEffect(() => {
    if (!moveFocus.current) return
    moveFocus.current = false
    grid.current?.querySelector<HTMLElement>('[tabindex="0"]')?.focus()
  }, [focused, view])

  const [year, month] = splitDay(focused)
  const months = view === "months"
  const blocked = (day: string) =>
    (min !== undefined && day < min) || (max !== undefined && day > max)
  const format = (options: Intl.DateTimeFormatOptions, day: string) =>
    new Intl.DateTimeFormat(intl, options).format(dayToDate(day))
  const weeks = monthGrid(focused)
  const step = months ? 12 : 1
  const canGo = (direction: 1 | -1) => {
    const [y, m] = splitDay(addMonths(toDay(year, month, 1), direction * step))
    if (direction < 0)
      return !min || (months ? toDay(y, 12, 31) : toDay(y, m + 1, 0)) >= min
    return !max || (months ? toDay(y, 1, 1) : toDay(y, m, 1)) <= max
  }

  function onKeyDown(event: KeyboardEvent) {
    const next: Record<string, () => string> = months
      ? {
          ArrowLeft: () => addMonths(focused, -1),
          ArrowRight: () => addMonths(focused, 1),
          ArrowUp: () => addMonths(focused, -3),
          ArrowDown: () => addMonths(focused, 3),
          PageUp: () => addMonths(focused, -12),
          PageDown: () => addMonths(focused, 12),
        }
      : {
          ArrowLeft: () => addDays(focused, -1),
          ArrowRight: () => addDays(focused, 1),
          ArrowUp: () => addDays(focused, -7),
          ArrowDown: () => addDays(focused, 7),
          Home: () => addDays(focused, -weekdayIndex(focused)),
          End: () => addDays(focused, 6 - weekdayIndex(focused)),
          PageUp: () => addMonths(focused, event.shiftKey ? -12 : -1),
          PageDown: () => addMonths(focused, event.shiftKey ? 12 : 1),
        }
    const move = next[event.key]
    if (!move) return
    event.preventDefault()
    moveFocus.current = true
    setFocused(clamp(move()))
  }

  return (
    <div data-slot="calendar" className={cn("w-63 select-none", className)}>
      <div className="flex items-center justify-between pb-2">
        <Button
          type="button"
          variant="ghost"
          size="icon-xs"
          aria-label={months ? t.previousYear : t.previousMonth}
          disabled={!canGo(-1)}
          onClick={() => setFocused(clamp(addMonths(focused, -step)))}
        >
          <ChevronLeftIcon />
        </Button>
        <Button
          type="button"
          variant="ghost"
          size="xs"
          aria-live="polite"
          title={months ? undefined : t.chooseMonth}
          onClick={() => setView(months ? "days" : "months")}
        >
          {months
            ? year
            : format({ month: "long", year: "numeric" }, toDay(year, month, 1))}
        </Button>
        <Button
          type="button"
          variant="ghost"
          size="icon-xs"
          aria-label={months ? t.nextYear : t.nextMonth}
          disabled={!canGo(1)}
          onClick={() => setFocused(clamp(addMonths(focused, step)))}
        >
          <ChevronRightIcon />
        </Button>
      </div>

      {months ? (
        <div
          ref={grid}
          onKeyDown={onKeyDown}
          className="grid h-61 grid-cols-3 gap-1"
        >
          {Array.from({ length: 12 }, (_, i) => {
            const first = toDay(year, i + 1, 1)
            const current = value?.startsWith(first.slice(0, 7))
            return (
              <button
                key={first}
                type="button"
                tabIndex={i + 1 === month ? 0 : -1}
                disabled={
                  (min !== undefined && toDay(year, i + 2, 0) < min) ||
                  (max !== undefined && first > max)
                }
                aria-pressed={current}
                className={cn(cell, current && selectedCell)}
                onClick={() => {
                  moveFocus.current = true
                  setFocused(clamp(addMonths(focused, i + 1 - month)))
                  setView("days")
                }}
              >
                {format({ month: "short" }, first)}
              </button>
            )
          })}
        </div>
      ) : (
        <div ref={grid} role="grid" onKeyDown={onKeyDown}>
          <div role="row" className="grid grid-cols-7">
            {weeks[0].map((day) => (
              <span
                key={day}
                role="columnheader"
                aria-label={format({ weekday: "long" }, day)}
                className="flex h-7 items-center justify-center text-xs text-subtle"
              >
                {format({ weekday: "short" }, day).slice(0, 2)}
              </span>
            ))}
          </div>
          {weeks.map((week) => (
            <div key={week[0]} role="row" className="grid grid-cols-7">
              {week.map((day) => {
                const [, m, d] = splitDay(day)
                const current = day === value
                return (
                  <div key={day} role="gridcell" aria-selected={current}>
                    <button
                      type="button"
                      tabIndex={day === focused ? 0 : -1}
                      disabled={blocked(day)}
                      aria-label={format({ dateStyle: "full" }, day)}
                      aria-current={day === today ? "date" : undefined}
                      onClick={() => onSelect(day)}
                      className={cn(
                        cell,
                        "size-9",
                        m !== month && "text-subtle",
                        day === today &&
                          "border border-gray-alpha-300 font-medium",
                        current && selectedCell
                      )}
                    >
                      {d}
                    </button>
                  </div>
                )
              })}
            </div>
          ))}
        </div>
      )}
    </div>
  )
}
