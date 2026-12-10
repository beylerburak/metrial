import { useState } from "react"

import { FormDialog } from "@/components/shared/form-dialog"
import {
  Field,
  FieldDescription,
  FieldError,
  FieldLabel,
} from "@/components/ui/field"
import {
  InputGroup,
  InputGroupAddon,
  InputGroupInput,
  InputGroupText,
} from "@/components/ui/input-group"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"
import { Switch } from "@/components/ui/switch"
import { useMessages } from "@/i18n"
import { ApiError } from "@/lib/api-client"
import { useErrorMessage } from "@/lib/use-error-message"

import { alertsMessages } from "../alerts-messages"
import { useMonitorMutations } from "../hooks/use-monitors"
import type { Monitor, MonitorMetric } from "../types"

const METRICS: MonitorMetric[] = [
  "cpu_percent",
  "memory_percent",
  "disk_percent",
  "http_5xx_percent",
  "uptime_down_minutes",
]
const DURATIONS = [5, 10, 15, 30, 60]

/** Suggested threshold for a new alert of each metric. */
const DEFAULT_THRESHOLD: Record<MonitorMetric, number> = {
  cpu_percent: 80,
  memory_percent: 80,
  disk_percent: 90,
  http_5xx_percent: 5,
  uptime_down_minutes: 5,
}

/** Shortest duration the metric's data supports (the server refuses anything shorter). */
const minDuration = (metric: MonitorMetric) =>
  metric === "disk_percent" ? 15 : 5

type MonitorDialogProps = {
  subscriptionId: number
  /** The alert to edit; `null` creates a new one. */
  monitor: Monitor | null
  open: boolean
  onOpenChange: (open: boolean) => void
}

/** Create or edit one alert. Closed when `open` is false (the form starts fresh each time). */
export function MonitorDialog({
  subscriptionId,
  monitor,
  open,
  onOpenChange,
}: MonitorDialogProps) {
  return open ? (
    <MonitorForm
      key={monitor?.id ?? "new"}
      subscriptionId={subscriptionId}
      monitor={monitor}
      onOpenChange={onOpenChange}
    />
  ) : null
}

function MonitorForm({
  subscriptionId,
  monitor,
  onOpenChange,
}: Omit<MonitorDialogProps, "open">) {
  const t = useMessages(alertsMessages)
  const f = t.form
  const errorMessage = useErrorMessage()
  const m = useMonitorMutations(subscriptionId)
  const mutation = monitor ? m.update : m.create
  const [metric, setMetric] = useState<MonitorMetric>(
    monitor?.metric ?? "http_5xx_percent"
  )
  const [threshold, setThreshold] = useState(
    String(monitor?.threshold ?? DEFAULT_THRESHOLD.http_5xx_percent)
  )
  const [duration, setDuration] = useState(monitor?.duration_minutes ?? 10)
  const [enabled, setEnabled] = useState(monitor?.enabled ?? true)
  const minutes = metric === "uptime_down_minutes"
  const unit = minutes ? f.unitMinutes : f.unitPercent
  const value = Number(threshold)
  const ready = threshold.trim() !== "" && Number.isFinite(value)

  // A validation error names its field and shows under it; the rest in the dialog.
  const apiError =
    mutation.error instanceof ApiError && mutation.error.field
      ? mutation.error
      : null
  const errorFor = (field: string) =>
    apiError?.field === field ? errorMessage(apiError) : null
  const generalError =
    mutation.isError && !apiError ? errorMessage(mutation.error) : null

  function pickMetric(next: MonitorMetric) {
    setMetric(next)
    setThreshold(String(DEFAULT_THRESHOLD[next]))
    setDuration((d) => Math.max(d, minDuration(next)))
  }

  function submit() {
    const done = { onSuccess: () => onOpenChange(false) }
    if (monitor) {
      m.update.mutate(
        {
          id: monitor.id,
          changes: {
            threshold: value,
            duration_minutes: duration,
            enabled,
          },
        },
        done
      )
    } else {
      m.create.mutate(
        { metric, threshold: value, duration_minutes: duration, enabled },
        done
      )
    }
  }

  return (
    <FormDialog
      open
      onOpenChange={(next) => {
        if (!next) mutation.reset()
        onOpenChange(next)
      }}
      title={monitor ? f.editTitle : f.createTitle}
      description={f.description}
      submitLabel={monitor ? f.save : f.submit}
      isPending={mutation.isPending}
      disabled={!ready}
      error={generalError}
      onSubmit={submit}
    >
      <Field data-invalid={errorFor("metric") ? true : undefined}>
        <FieldLabel htmlFor="monitor-metric">{f.metric}</FieldLabel>
        <Select
          value={metric}
          disabled={monitor !== null}
          onValueChange={(v) => pickMetric(v as MonitorMetric)}
        >
          <SelectTrigger id="monitor-metric" className="w-full">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {METRICS.map((id) => (
              <SelectItem key={id} value={id}>
                {t.metricNames[id]}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
        <FieldDescription>{t.metricHints[metric]}</FieldDescription>
        {errorFor("metric") ? (
          <FieldError>{errorFor("metric")}</FieldError>
        ) : null}
      </Field>
      <Field data-invalid={errorFor("threshold") ? true : undefined}>
        <FieldLabel htmlFor="monitor-threshold">{f.threshold}</FieldLabel>
        <InputGroup>
          <InputGroupInput
            id="monitor-threshold"
            type="number"
            inputMode="decimal"
            step="any"
            min={0}
            className="tabular-nums"
            value={threshold}
            aria-invalid={errorFor("threshold") ? true : undefined}
            onChange={(e) => setThreshold(e.target.value)}
            required
          />
          <InputGroupAddon align="inline-end">
            <InputGroupText>{unit}</InputGroupText>
          </InputGroupAddon>
        </InputGroup>
        {errorFor("threshold") ? (
          <FieldError>{errorFor("threshold")}</FieldError>
        ) : null}
      </Field>
      <Field data-invalid={errorFor("duration_minutes") ? true : undefined}>
        <FieldLabel htmlFor="monitor-duration">{f.duration}</FieldLabel>
        <Select
          value={String(duration)}
          onValueChange={(v) => setDuration(Number(v))}
        >
          <SelectTrigger id="monitor-duration" className="w-full">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {DURATIONS.filter((d) => d >= minDuration(metric)).map((d) => (
              <SelectItem key={d} value={String(d)}>
                {f.durationOption(d)}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
        {errorFor("duration_minutes") ? (
          <FieldError>{errorFor("duration_minutes")}</FieldError>
        ) : null}
      </Field>
      <Field orientation="horizontal">
        <Switch
          id="monitor-enabled"
          checked={enabled}
          onCheckedChange={setEnabled}
        />
        <div className="flex flex-col gap-0.5">
          <FieldLabel htmlFor="monitor-enabled">{f.enabled}</FieldLabel>
          <FieldDescription>{f.enabledHint}</FieldDescription>
        </div>
      </Field>
    </FormDialog>
  )
}
