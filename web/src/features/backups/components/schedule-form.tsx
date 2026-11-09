import { CircleAlertIcon, InfoIcon } from "lucide-react"
import { useState } from "react"
import { toast } from "sonner"
import {
  useMutation,
  useQuery,
  useQueryClient,
  type UseMutationResult,
} from "@tanstack/react-query"

import { Callout } from "@/components/shared/callout"
import { SectionHeader } from "@/components/shared/section-card"
import { SegmentedControl } from "@/components/shared/segmented-control"
import { SettingsForm } from "@/components/shared/settings-form"
import { SettingsRow, SettingsRows } from "@/components/shared/settings-rows"
import { Alert, AlertDescription } from "@/components/ui/alert"
import { Checkbox } from "@/components/ui/checkbox"
import { Input } from "@/components/ui/input"
import { Label } from "@/components/ui/label"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"
import { Switch } from "@/components/ui/switch"
import { actionsQueryKey } from "@/features/activity"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { getSchedule, saveSchedule } from "../api"
import { destinationsQueryKey } from "../hooks/use-destinations"
import { backupsMessages } from "../messages"
import type { BackupContent, Frequency, Schedule } from "../types"
import { DestinationSelect } from "./destination-select"

/**
 * The backup schedule: one form for a subscription (`scope` = its id) and for the admin's global
 * default (`scope` 0). Times are UTC.
 */
export function ScheduleForm({ scope = 0 }: { scope?: number }) {
  const t = useMessages(backupsMessages)
  const errorMessage = useErrorMessage()
  const client = useQueryClient()
  const query = useQuery({
    queryKey: ["backup-schedule", scope],
    queryFn: () => getSchedule(scope),
  })
  const mutation = useMutation({
    mutationFn: saveSchedule,
    onSuccess: async () => {
      toast.success(t.scheduleSavedToast)
      await client.invalidateQueries({ queryKey: ["backup-schedule"] })
      await client.invalidateQueries({ queryKey: destinationsQueryKey })
      await client.invalidateQueries({ queryKey: actionsQueryKey })
    },
  })
  const s = query.data
  const [resets, setResets] = useState(0)
  return (
    <section className="flex min-w-0 flex-col gap-3">
      <SectionHeader
        title={scope === 0 ? t.schedule.defaultTitle : t.schedule.title}
        description={
          scope === 0 ? t.schedule.defaultDescription : t.schedule.description
        }
      />
      {query.error ? (
        <Alert variant="destructive" role="alert">
          <CircleAlertIcon />
          <AlertDescription>{errorMessage(query.error)}</AlertDescription>
        </Alert>
      ) : !s ? (
        <p className="text-sm text-secondary">{t.loading}</p>
      ) : (
        <>
          {s.scope !== scope ? (
            <Callout icon={InfoIcon} lead={t.schedule.inherit} />
          ) : null}
          <ScheduleFields
            key={`${JSON.stringify(s)}-${resets}`}
            s={s}
            onReset={() => setResets((n) => n + 1)}
            scope={scope}
            mutation={mutation}
          />
        </>
      )}
    </section>
  )
}

const CONTENT_KEYS = ["files", "databases", "mail"] as const

function ScheduleFields({
  s,
  scope,
  mutation,
  onReset,
}: {
  s: Schedule
  onReset: () => void
  scope: number
  mutation: UseMutationResult<unknown, Error, Schedule>
}) {
  const t = useMessages(backupsMessages)
  const errorMessage = useErrorMessage()
  const p = t.schedule
  const [draft, setDraft] = useState({
    ...s,
    excludes: s.excludes.join(", "),
  })
  const set = <K extends keyof typeof draft>(
    key: K,
    value: (typeof draft)[K]
  ) => setDraft((d) => ({ ...d, [key]: value }))
  const num =
    (
      key:
        | "hour"
        | "minute"
        | "day_of_month"
        | "keep_last"
        | "keep_daily"
        | "keep_weekly"
        | "keep_monthly"
    ) =>
    (event: React.ChangeEvent<HTMLInputElement>) =>
      set(key, Number(event.target.value))
  const showHour = draft.frequency !== "hourly"

  return (
    <SettingsForm
      className="max-w-none gap-4"
      saveLabel={p.save}
      resetLabel={p.reset}
      pending={mutation.isPending}
      onReset={onReset}
      onSubmit={() =>
        mutation.mutate({
          ...draft,
          scope,
          excludes: draft.excludes
            .split(",")
            .map((x) => x.trim())
            .filter(Boolean),
        })
      }
    >
      {mutation.error ? (
        <Alert variant="destructive" role="alert">
          <CircleAlertIcon />
          <AlertDescription>{errorMessage(mutation.error)}</AlertDescription>
        </Alert>
      ) : null}
      <SettingsRows>
        <SettingsRow
          title={p.enabled}
          description={p.enabledHint}
          action={
            <Switch
              id="schedule-enabled"
              aria-label={p.enabled}
              checked={draft.enabled}
              onCheckedChange={(v) => set("enabled", v)}
            />
          }
        />
        <SettingsRow
          title={p.destination}
          description={p.destinationHint}
          action={
            <div className="w-56">
              <DestinationSelect
                id="schedule-destination"
                value={draft.destination_id}
                onChange={(v) => set("destination_id", v)}
              />
            </div>
          }
        />
        <SettingsRow
          title={p.frequency}
          action={
            <SegmentedControl<Frequency>
              aria-label={p.frequency}
              size="sm"
              value={draft.frequency}
              onValueChange={(v) => set("frequency", v)}
              options={[
                { value: "hourly", label: p.hourly },
                { value: "daily", label: p.daily },
                { value: "weekly", label: p.weekly },
                { value: "monthly", label: p.monthly },
              ]}
            />
          }
        />
        <SettingsRow
          title={p.runAt}
          description={p.runAtHint}
          action={
            <>
              {draft.frequency === "weekly" ? (
                <Select
                  value={String(draft.weekday)}
                  onValueChange={(v) => set("weekday", Number(v))}
                >
                  <SelectTrigger aria-label={p.weekday} className="w-36">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    {p.weekdays.map((name, i) => (
                      <SelectItem key={name} value={String(i + 1)}>
                        {name}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
              ) : null}
              {draft.frequency === "monthly" ? (
                <>
                  <label
                    htmlFor="schedule-day"
                    className="text-sm text-secondary"
                  >
                    {p.dayOfMonth}
                  </label>
                  <NumberInput
                    id="schedule-day"
                    label={p.dayOfMonth}
                    min={1}
                    max={28}
                    value={draft.day_of_month}
                    onChange={num("day_of_month")}
                  />
                </>
              ) : null}
              {showHour ? (
                <>
                  <NumberInput
                    id="schedule-hour"
                    label={p.hour}
                    max={23}
                    value={draft.hour}
                    onChange={num("hour")}
                  />
                  <span aria-hidden className="text-secondary">
                    :
                  </span>
                </>
              ) : (
                <label
                  htmlFor="schedule-minute"
                  className="text-sm text-secondary"
                >
                  {p.atMinute}
                </label>
              )}
              <NumberInput
                id="schedule-minute"
                label={p.minute}
                max={59}
                value={draft.minute}
                onChange={num("minute")}
              />
            </>
          }
        />
        <SettingsRow title={p.content} description={p.contentHint}>
          <div className="mt-2 flex flex-wrap gap-x-5 gap-y-2">
            {CONTENT_KEYS.map((key) => (
              <div key={key} className="flex items-center gap-2">
                <Checkbox
                  id={`schedule-content-${key}`}
                  checked={draft.content[key]}
                  onCheckedChange={(v) =>
                    set("content", {
                      ...draft.content,
                      [key]: v === true,
                    } satisfies BackupContent)
                  }
                />
                <Label htmlFor={`schedule-content-${key}`}>
                  {t.contentLabels[key]}
                </Label>
              </div>
            ))}
          </div>
        </SettingsRow>
        <SettingsRow
          title={p.mode}
          description={p.modeHint}
          action={
            <SegmentedControl
              aria-label={p.mode}
              size="sm"
              value={draft.mode}
              onValueChange={(v) => set("mode", v)}
              options={[
                { value: "incremental", label: t.mode.incremental },
                { value: "archive", label: t.mode.archive },
              ]}
            />
          }
        />
        <SettingsRow title={p.keep} description={p.keepHint}>
          <div className="mt-2 flex flex-wrap gap-x-5 gap-y-2">
            {(
              [
                ["keep_last", p.keepLast],
                ["keep_daily", p.keepDaily],
                ["keep_weekly", p.keepWeekly],
                ["keep_monthly", p.keepMonthly],
              ] as const
            ).map(([key, label]) => (
              <div key={key} className="flex items-center gap-2">
                <label
                  htmlFor={`schedule-${key}`}
                  className="text-sm text-secondary"
                >
                  {label}
                </label>
                <NumberInput
                  id={`schedule-${key}`}
                  label={label}
                  max={999}
                  value={draft[key]}
                  onChange={num(key)}
                />
              </div>
            ))}
          </div>
        </SettingsRow>
        <SettingsRow title={p.excludes} description={p.excludesHint}>
          <Input
            id="schedule-excludes"
            aria-label={p.excludes}
            className="mt-2 max-w-xl"
            value={draft.excludes}
            onChange={(event) => set("excludes", event.target.value)}
          />
        </SettingsRow>
      </SettingsRows>
    </SettingsForm>
  )
}

/** Compact number field of a settings row. */
function NumberInput({
  id,
  label,
  min = 0,
  max,
  value,
  onChange,
}: {
  id: string
  label: string
  min?: number
  max: number
  value: number
  onChange: (event: React.ChangeEvent<HTMLInputElement>) => void
}) {
  return (
    <Input
      id={id}
      type="number"
      size="sm"
      aria-label={label}
      min={min}
      max={max}
      required
      className="w-16 tabular-nums"
      value={value}
      onChange={onChange}
    />
  )
}
