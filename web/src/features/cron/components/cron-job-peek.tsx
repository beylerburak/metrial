import { TimerIcon } from "lucide-react"
import { useState } from "react"

import { FormSection } from "@/components/shared/form-section"
import { SidePeekForm } from "@/components/shared/side-peek"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { Switch } from "@/components/ui/switch"
import { Textarea } from "@/components/ui/textarea"
import { commonMessages, useMessages } from "@/i18n"
import { readInt, readString } from "@/lib/form-data"
import { useErrorMessage } from "@/lib/use-error-message"

import { useCronMutations } from "../hooks/use-cron"
import { cronMessages } from "../messages"
import type { CronJob, NewCronJob } from "../types"
import { ScheduleField } from "./schedule-field"

type CronJobPeekProps = {
  subscriptionId: number
  /** The job to edit; `null` creates a new one. */
  job: CronJob | null
  open: boolean
  onOpenChange: (open: boolean) => void
}

const DEFAULT_SCHEDULE = "0 3 * * *"

function toJob(form: FormData, schedule: string): NewCronJob {
  return {
    schedule: schedule.trim(),
    command: readString(form, "command"),
    timeout_secs: readInt(form, "timeout_secs"),
    enabled: form.has("enabled"),
  }
}

/** Create/edit side peek of a cron job: schedule (preset or expression), command, timeout. */
export function CronJobPeek({
  subscriptionId,
  job,
  open,
  onOpenChange,
}: CronJobPeekProps) {
  const t = useMessages(cronMessages)
  const common = useMessages(commonMessages)
  const f = t.form
  const m = useCronMutations(subscriptionId)
  const mutation = job ? m.update : m.create
  const errorMessage = useErrorMessage()
  const [schedule, setSchedule] = useState(job?.schedule ?? DEFAULT_SCHEDULE)

  const error = mutation.isError ? errorMessage(mutation.error) : null

  return (
    <SidePeekForm
      open={open}
      onOpenChange={onOpenChange}
      icon={TimerIcon}
      title={job ? f.editTitle : f.createTitle}
      submitLabel={job ? common.save : f.create}
      isPending={mutation.isPending}
      error={error}
      onSubmit={(form) =>
        job
          ? m.update.mutateAsync({
              id: job.id,
              changes: toJob(form, schedule),
            })
          : m.create.mutateAsync(toJob(form, schedule))
      }
      onClose={() => {
        m.create.reset()
        m.update.reset()
      }}
    >
      <FormSection
        title={f.scheduleSection.title}
        description={f.scheduleSection.description}
      >
        <ScheduleField value={schedule} onChange={setSchedule} />
      </FormSection>
      <FormSection
        title={f.commandSection.title}
        description={f.commandSection.description}
      >
        <Field>
          <FieldLabel htmlFor="cron-command">{f.command}</FieldLabel>
          <Textarea
            id="cron-command"
            name="command"
            rows={3}
            className="font-mono text-sm"
            placeholder={f.commandPlaceholder}
            defaultValue={job?.command}
            spellCheck={false}
            required
            autoFocus
          />
        </Field>
        <Field>
          <FieldLabel htmlFor="cron-timeout">{f.timeout}</FieldLabel>
          <Input
            id="cron-timeout"
            name="timeout_secs"
            type="number"
            min={1}
            max={86400}
            defaultValue={job?.timeout_secs ?? 3600}
            required
          />
          <FieldDescription>{f.timeoutHint}</FieldDescription>
        </Field>
        <Field
          orientation="horizontal"
          className="items-center justify-between gap-6"
        >
          <div className="flex flex-col gap-1">
            <FieldLabel htmlFor="cron-enabled">{f.enabled}</FieldLabel>
            <FieldDescription>{f.enabledHint}</FieldDescription>
          </div>
          <Switch
            id="cron-enabled"
            name="enabled"
            defaultChecked={job?.enabled ?? true}
          />
        </Field>
      </FormSection>
    </SidePeekForm>
  )
}
