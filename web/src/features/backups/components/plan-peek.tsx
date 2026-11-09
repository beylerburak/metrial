import { CalendarClockIcon } from "lucide-react"
import { useState } from "react"
import { toast } from "sonner"

import { SegmentedControl } from "@/components/shared/segmented-control"
import { SidePeekForm } from "@/components/shared/side-peek"
import {
  Field,
  FieldDescription,
  FieldLabel,
  FieldSeparator,
  FieldTitle,
} from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { Label } from "@/components/ui/label"
import { Switch } from "@/components/ui/switch"
import { useFormatters } from "@/lib/use-formatters"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { useSavePlan } from "../hooks/use-plans"
import {
  newDraft,
  toDraft,
  toInput,
  type PlanDraft,
  type SetDraft,
} from "../lib/plan-draft"
import { backupsMessages } from "../messages"
import { planMessages } from "../plan-messages"
import type { Plan } from "../plan-types"
import type { BackupMode } from "../types"
import { DestinationSelect } from "./destination-select"
import { PlanScopeFields } from "./plan-scope-fields"
import { PlanWhenFields } from "./plan-when-fields"

type Props = {
  open: boolean
  onOpenChange: (open: boolean) => void
  /** Set to edit; null to create. */
  plan: Plan | null
}

/** Create or edit a server backup plan in the right side peek. */
export function PlanPeek(props: Props) {
  // Remount per opening so every open starts from the saved values.
  return (
    <PlanPeekForm key={`${props.open}-${props.plan?.id ?? "new"}`} {...props} />
  )
}

const KEEP = [
  ["keep_last", "keepLast"],
  ["keep_daily", "keepDaily"],
  ["keep_weekly", "keepWeekly"],
  ["keep_monthly", "keepMonthly"],
] as const

function PlanPeekForm({ open, onOpenChange, plan }: Props) {
  const t = useMessages(planMessages)
  const p = t.peek
  const b = useMessages(backupsMessages)
  const errorMessage = useErrorMessage()
  const { formatDateTime } = useFormatters()
  const save = useSavePlan()
  const [draft, setDraft] = useState<PlanDraft>(() =>
    plan ? toDraft(plan) : newDraft()
  )
  const [localError, setLocalError] = useState<string | null>(null)
  const set: SetDraft = (key, value) =>
    setDraft((d) => ({ ...d, [key]: value }))

  async function submit() {
    setLocalError(null)
    save.reset()
    if (draft.frequency === "times" && draft.times.length === 0) {
      setLocalError(p.timesRequired)
      throw new Error(p.timesRequired)
    }
    if (draft.subscriptions === "none" && !draft.include_panel) {
      setLocalError(p.noneWithoutPanel)
      throw new Error(p.noneWithoutPanel)
    }
    await save.mutateAsync({ id: plan?.id, body: toInput(draft) })
    toast.success(plan ? t.savedToast : t.createdToast)
  }

  const error =
    localError ?? (save.error ? errorMessage(save.error) : undefined)

  return (
    <SidePeekForm
      open={open}
      onOpenChange={onOpenChange}
      icon={CalendarClockIcon}
      title={plan ? p.editTitle : p.createTitle}
      description={p.description}
      submitLabel={plan ? p.save : p.submit}
      isPending={save.isPending}
      error={error}
      onSubmit={submit}
    >
      <Field>
        <FieldLabel htmlFor="plan-name">{p.name}</FieldLabel>
        <Input
          id="plan-name"
          required
          maxLength={80}
          autoComplete="off"
          placeholder={p.namePlaceholder}
          value={draft.name}
          onChange={(e) => set("name", e.target.value)}
        />
      </Field>
      <Field orientation="horizontal" className="items-center justify-between">
        <div className="flex min-w-0 flex-col">
          <Label htmlFor="plan-enabled">{p.enabled}</Label>
          <FieldDescription>{p.enabledHint}</FieldDescription>
        </div>
        <Switch
          id="plan-enabled"
          checked={draft.enabled}
          onCheckedChange={(v) => set("enabled", v)}
        />
      </Field>
      <Field>
        <FieldLabel htmlFor="plan-destination">{p.destination}</FieldLabel>
        <DestinationSelect
          id="plan-destination"
          value={draft.destination_id}
          onChange={(v) => set("destination_id", v)}
        />
        <FieldDescription>{p.destinationHint}</FieldDescription>
      </Field>

      <FieldSeparator />
      <PlanWhenFields draft={draft} set={set} />
      {plan ? (
        <p className="text-sm text-secondary">
          {plan.enabled && plan.next_run
            ? p.nextRunLine(
                formatDateTime(plan.next_run),
                plan.next_run.slice(0, 16).replace("T", " ")
              )
            : p.notScheduled}
        </p>
      ) : null}

      <FieldSeparator />
      <PlanScopeFields draft={draft} set={set} />

      <FieldSeparator />
      <Field>
        <FieldTitle>{p.mode}</FieldTitle>
        <SegmentedControl<BackupMode>
          aria-label={p.mode}
          fullWidth
          value={draft.mode}
          onValueChange={(v) => set("mode", v)}
          options={[
            { value: "incremental", label: b.mode.incremental },
            { value: "archive", label: b.mode.archive },
          ]}
        />
        <FieldDescription>{p.modeHint}</FieldDescription>
      </Field>
      <Field>
        <FieldTitle>{p.retention}</FieldTitle>
        <div className="grid grid-cols-4 gap-3">
          {KEEP.map(([key, label]) => (
            <div key={key} className="flex flex-col gap-1">
              <Label
                htmlFor={`plan-${key}`}
                className="font-normal text-secondary"
              >
                {p[label]}
              </Label>
              <Input
                id={`plan-${key}`}
                type="number"
                min={0}
                required
                className="tabular-nums"
                value={draft[key]}
                onChange={(e) => set(key, Number(e.target.value))}
              />
            </div>
          ))}
        </div>
        <FieldDescription>{p.retentionHint}</FieldDescription>
      </Field>
      <Field>
        <FieldLabel htmlFor="plan-excludes">{p.excludes}</FieldLabel>
        <Input
          id="plan-excludes"
          autoComplete="off"
          value={draft.excludes}
          onChange={(e) => set("excludes", e.target.value)}
        />
        <FieldDescription>{p.excludesHint}</FieldDescription>
      </Field>
      <Field>
        <FieldLabel htmlFor="plan-concurrency">{p.concurrency}</FieldLabel>
        <Input
          id="plan-concurrency"
          type="number"
          min={1}
          max={4}
          required
          className="w-24 tabular-nums"
          value={draft.concurrency}
          onChange={(e) => set("concurrency", Number(e.target.value))}
        />
        <FieldDescription>{p.concurrencyHint}</FieldDescription>
      </Field>
    </SidePeekForm>
  )
}
