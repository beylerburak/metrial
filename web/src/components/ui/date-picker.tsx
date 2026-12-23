import { useEffect, useRef, useState } from "react"
import { CalendarIcon } from "lucide-react"

import { Button } from "@/components/ui/button"
import { Calendar } from "@/components/ui/calendar"
import { FormValue } from "@/components/ui/form-value"
import {
  InputGroup,
  InputGroupAddon,
  InputGroupButton,
  InputGroupInput,
} from "@/components/ui/input-group"
import { Popover, PopoverAnchor, PopoverContent } from "@/components/ui/popover"
import { INTL_LOCALES, commonMessages, useLocale, useMessages } from "@/i18n"
import { parseDay } from "@/lib/calendar-days"
import { todayString } from "@/lib/dates"
import { useFormatters } from "@/lib/use-formatters"
import { cn } from "@/lib/utils"

type DatePickerProps = {
  /** `YYYY-MM-DD`, or "" for no date. */
  value?: string
  defaultValue?: string
  onValueChange?: (day: string) => void
  min?: string
  max?: string
  id?: string
  /** Submitted as `YYYY-MM-DD`. */
  name?: string
  required?: boolean
  disabled?: boolean
  placeholder?: string
  size?: "sm" | "md"
  className?: string
}

/**
 * A date field: type a date ("30.12.2027", "30 Dec 2027") or pick it in the calendar that opens
 * under it. Text that is not a date, or is out of range, blocks the form's submit.
 */
export function DatePicker({
  value,
  defaultValue = "",
  onValueChange,
  min,
  max,
  id,
  name,
  required,
  disabled,
  placeholder,
  size = "md",
  className,
}: DatePickerProps) {
  const t = useMessages(commonMessages).date
  const intl = INTL_LOCALES[useLocale()]
  const { formatDay } = useFormatters()
  const group = useRef<HTMLDivElement>(null)
  const input = useRef<HTMLInputElement>(null)
  const calendar = useRef<HTMLDivElement>(null)
  const [open, setOpen] = useState(false)
  const [inner, setInner] = useState(defaultValue)
  // What is being typed; null while the field shows the stored date.
  const [draft, setDraft] = useState<string | null>(null)
  const current = value ?? inner
  const typed = draft === null ? null : parseDay(draft, intl)
  const day = draft === null ? current : (typed ?? "")

  const today = todayString()
  const outOfRange = (d: string) =>
    (min && d < min) || (max && d > max) ? true : false
  const problem =
    draft?.trim() && !typed
      ? t.invalid
      : day && min && day < min
        ? t.tooEarly(formatDay(min))
        : day && max && day > max
          ? t.tooLate(formatDay(max))
          : ""

  useEffect(() => {
    input.current?.setCustomValidity(problem)
  }, [problem])

  function store(next: string) {
    setDraft(null)
    setInner(next)
    if (next !== current) onValueChange?.(next)
  }

  /** Leaving the field or Enter: keep a real date, leave anything else to be corrected. */
  function commit() {
    if (draft === null) return
    if (draft.trim() === "") store("")
    else if (typed) store(typed)
  }

  function pick(next: string) {
    store(next)
    setOpen(false)
    input.current?.focus()
  }

  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverAnchor asChild>
        <InputGroup
          ref={group}
          data-disabled={disabled}
          className={cn(size === "sm" && "h-8 rounded-lg", className)}
        >
          <InputGroupInput
            ref={input}
            id={id}
            size={size}
            disabled={disabled}
            required={required}
            autoComplete="off"
            spellCheck={false}
            // On a phone the calendar is the keyboard.
            inputMode={
              window.matchMedia("(pointer: coarse)").matches ? "none" : "text"
            }
            placeholder={placeholder ?? t.placeholder}
            value={draft ?? (current ? formatDay(current) : "")}
            aria-invalid={
              (draft === null || !open) && problem ? true : undefined
            }
            onChange={(event) => setDraft(event.target.value)}
            onBlur={commit}
            onClick={() => setOpen(true)}
            onKeyDown={(event) => {
              if (event.key === "Enter") commit()
              if (event.key === "Tab") setOpen(false)
              if (event.key === "ArrowDown") {
                event.preventDefault()
                commit()
                setOpen(true)
                requestAnimationFrame(() =>
                  calendar.current
                    ?.querySelector<HTMLElement>('[role="grid"] [tabindex="0"]')
                    ?.focus()
                )
              }
            }}
          />
          <InputGroupAddon align="inline-end">
            <InputGroupButton
              size="icon-xs"
              aria-label={t.open}
              aria-expanded={open}
              disabled={disabled}
              // The field keeps the focus, so typing still works with the calendar open.
              onMouseDown={(event) => event.preventDefault()}
              onClick={() => {
                input.current?.focus()
                setOpen(!open)
              }}
            >
              <CalendarIcon strokeWidth={1.5} className="text-secondary" />
            </InputGroupButton>
          </InputGroupAddon>
          {name ? (
            <FormValue name={name} value={current} disabled={disabled} />
          ) : null}
        </InputGroup>
      </PopoverAnchor>
      <PopoverContent
        ref={calendar}
        align="start"
        className="w-auto gap-2 p-3"
        onOpenAutoFocus={(event) => event.preventDefault()}
        onCloseAutoFocus={(event) => event.preventDefault()}
        onInteractOutside={(event) => {
          if (group.current?.contains(event.target as Node))
            event.preventDefault()
        }}
      >
        <Calendar value={day} min={min} max={max} onSelect={pick} />
        <div className="flex items-center justify-between">
          <Button
            type="button"
            variant="ghost"
            size="xs"
            disabled={outOfRange(today)}
            onClick={() => pick(today)}
          >
            {t.today}
          </Button>
          {!required && day ? (
            <Button
              type="button"
              variant="ghost"
              size="xs"
              className="text-secondary"
              onClick={() => pick("")}
            >
              {t.clear}
            </Button>
          ) : null}
        </div>
      </PopoverContent>
    </Popover>
  )
}
