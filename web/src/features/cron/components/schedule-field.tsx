import { CalendarClockIcon, CircleAlertIcon } from "lucide-react"

import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"
import { useMessages } from "@/i18n"

import { PRESETS, describeSchedule, presetOf } from "../lib/schedule"
import { cronMessages } from "../messages"

type ScheduleFieldProps = {
  value: string
  onChange: (schedule: string) => void
}

/** Preset picker plus the raw cron expression, with a live readable preview. */
export function ScheduleField({ value, onChange }: ScheduleFieldProps) {
  const t = useMessages(cronMessages)
  const f = t.form
  const preset = presetOf(value)
  const description = describeSchedule(value)

  return (
    <>
      <Field>
        <FieldLabel htmlFor="cron-preset">{f.preset}</FieldLabel>
        <Select
          value={preset}
          onValueChange={(key) => {
            const p = PRESETS.find((p) => p.key === key)
            if (p) onChange(p.schedule)
          }}
        >
          <SelectTrigger id="cron-preset">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {PRESETS.map((p) => (
              <SelectItem key={p.key} value={p.key}>
                {f.presets[p.key]}
              </SelectItem>
            ))}
            <SelectItem value="custom" disabled={preset !== "custom"}>
              {f.presets.custom}
            </SelectItem>
          </SelectContent>
        </Select>
      </Field>
      <Field>
        <FieldLabel htmlFor="cron-schedule">{f.expression}</FieldLabel>
        <Input
          id="cron-schedule"
          name="schedule"
          value={value}
          onChange={(e) => onChange(e.target.value)}
          className="font-mono"
          autoComplete="off"
          spellCheck={false}
          required
        />
        <FieldDescription>{f.expressionHint}</FieldDescription>
        <p
          className={
            description
              ? "flex items-center gap-2 text-sm font-medium"
              : "flex items-center gap-2 text-sm text-error"
          }
          aria-live="polite"
          data-testid="cron-preview"
        >
          {description ? (
            <CalendarClockIcon className="size-4 text-secondary" />
          ) : (
            <CircleAlertIcon className="size-4" />
          )}
          {description ? t.describe(description) : t.invalidSchedule}
        </p>
      </Field>
    </>
  )
}
