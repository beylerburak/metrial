import { PlusIcon, XIcon } from "lucide-react"
import { useState } from "react"

import { SegmentedControl } from "@/components/shared/segmented-control"
import { Button } from "@/components/ui/button"
import {
  Field,
  FieldDescription,
  FieldLabel,
  FieldTitle,
} from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"
import { useMessages } from "@/i18n"

import { clock } from "../lib/plan-describe"
import type { PlanDraft, SetDraft } from "../lib/plan-draft"
import { backupsMessages } from "../messages"
import { planMessages } from "../plan-messages"
import type { PlanFrequency } from "../plan-types"

const EVERY_HOURS = [1, 2, 3, 4, 6, 8, 12, 24]
const FREQUENCIES: PlanFrequency[] = [
  "hours",
  "times",
  "daily",
  "weekly",
  "monthly",
]

/** "3:5", "03:05" → "03:05"; null when it is not a time of day. */
function parseClock(text: string): string | null {
  const match = /^(\d{1,2}):(\d{1,2})$/.exec(text.trim())
  if (!match) return null
  const [h, m] = [Number(match[1]), Number(match[2])]
  return h < 24 && m < 60 ? clock(h, m) : null
}

/** Frequency of a plan and when it runs (UTC). */
export function PlanWhenFields({
  draft,
  set,
}: {
  draft: PlanDraft
  set: SetDraft
}) {
  const t = useMessages(planMessages)
  const p = t.peek
  const weekdays = useMessages(backupsMessages).schedule.weekdays

  return (
    <>
      <Field>
        <FieldTitle>{p.when}</FieldTitle>
        <SegmentedControl<PlanFrequency>
          aria-label={p.when}
          fullWidth
          value={draft.frequency}
          onValueChange={(v) => {
            set("frequency", v)
            // "Every 24 hours" is the stored default; hourly plans usually want less.
            if (v === "hours" && draft.every_hours === 24) {
              set("every_hours", 6)
            }
            if (v === "times" && draft.times.length === 0) {
              set("times", [clock(draft.hour, draft.minute)])
            }
          }}
          options={FREQUENCIES.map((value) => ({
            value,
            label: p.frequencies[value],
          }))}
        />
        <FieldDescription>{p.utc}</FieldDescription>
      </Field>

      {draft.frequency === "times" ? (
        <TimesField times={draft.times} onChange={(v) => set("times", v)} />
      ) : (
        <div className="flex flex-wrap items-end gap-3">
          {draft.frequency === "hours" ? (
            <Field className="w-auto">
              <FieldLabel htmlFor="plan-every">{p.every}</FieldLabel>
              <Select
                value={String(draft.every_hours)}
                onValueChange={(v) => set("every_hours", Number(v))}
              >
                <SelectTrigger id="plan-every" className="w-40">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  {EVERY_HOURS.map((n) => (
                    <SelectItem key={n} value={String(n)}>
                      {p.hours(n)}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </Field>
          ) : null}
          {draft.frequency === "weekly" ? (
            <Field className="w-auto">
              <FieldLabel htmlFor="plan-weekday">{p.weekday}</FieldLabel>
              <Select
                value={String(draft.weekday)}
                onValueChange={(v) => set("weekday", Number(v))}
              >
                <SelectTrigger id="plan-weekday" className="w-40">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  {weekdays.map((name, i) => (
                    <SelectItem key={name} value={String(i + 1)}>
                      {name}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </Field>
          ) : null}
          {draft.frequency === "monthly" ? (
            <Field className="w-auto">
              <FieldLabel htmlFor="plan-day">{p.dayOfMonth}</FieldLabel>
              <Input
                id="plan-day"
                type="number"
                min={1}
                max={28}
                required
                className="w-24 tabular-nums"
                value={draft.day_of_month}
                onChange={(e) => set("day_of_month", Number(e.target.value))}
              />
            </Field>
          ) : null}
          <Field className="w-auto">
            <FieldLabel htmlFor="plan-hour">
              {draft.frequency === "hours" ? p.from : p.at}
            </FieldLabel>
            <div className="flex items-center gap-1.5">
              <Input
                id="plan-hour"
                type="number"
                aria-label={p.hour}
                min={0}
                max={23}
                required
                className="w-20 tabular-nums"
                value={draft.hour}
                onChange={(e) => set("hour", Number(e.target.value))}
              />
              <span aria-hidden className="text-secondary">
                :
              </span>
              <Input
                id="plan-minute"
                type="number"
                aria-label={p.minute}
                min={0}
                max={59}
                required
                className="w-20 tabular-nums"
                value={draft.minute}
                onChange={(e) => set("minute", Number(e.target.value))}
              />
            </div>
          </Field>
        </div>
      )}
    </>
  )
}

/** Editable list of "HH:MM" times (1-24). */
function TimesField({
  times,
  onChange,
}: {
  times: string[]
  onChange: (times: string[]) => void
}) {
  const p = useMessages(planMessages).peek
  const [text, setText] = useState("")
  const parsed = parseClock(text)
  const add = () => {
    if (!parsed || times.includes(parsed) || times.length >= 24) return
    onChange([...times, parsed].sort())
    setText("")
  }

  return (
    <Field>
      <FieldLabel htmlFor="plan-time">{p.times}</FieldLabel>
      {times.length > 0 ? (
        <ul className="flex flex-wrap gap-1.5">
          {times.map((time) => (
            <li
              key={time}
              className="flex h-8 items-center gap-1 rounded-lg border border-gray-alpha-200 pr-1 pl-2.5 text-sm tabular-nums"
            >
              {time}
              <Button
                type="button"
                variant="ghost"
                size="icon-2xs"
                aria-label={p.removeTime(time)}
                onClick={() => onChange(times.filter((x) => x !== time))}
              >
                <XIcon />
              </Button>
            </li>
          ))}
        </ul>
      ) : null}
      <div className="flex items-center gap-2">
        <Input
          id="plan-time"
          placeholder="HH:MM"
          inputMode="numeric"
          autoComplete="off"
          className="w-28 tabular-nums"
          value={text}
          aria-invalid={text !== "" && !parsed}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") {
              e.preventDefault()
              add()
            }
          }}
        />
        <Button
          type="button"
          variant="outline"
          size="sm"
          disabled={!parsed || times.length >= 24}
          onClick={add}
        >
          <PlusIcon />
          {p.addTime}
        </Button>
      </div>
      <FieldDescription>{p.timesHint}</FieldDescription>
    </Field>
  )
}
