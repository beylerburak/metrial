import { useState } from "react"

import { FormDialog } from "@/components/shared/form-dialog"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import {
  InputGroup,
  InputGroupAddon,
  InputGroupInput,
  InputGroupText,
} from "@/components/ui/input-group"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"
import { projectName } from "@/lib/project-name"

import { useSubscription } from "../hooks/use-subscription"
import { useUpdateLimits } from "../hooks/use-update-limits"
import { toLimitChanges, toLimitsForm, type LimitsForm } from "../lib/limits"
import { subscriptionsMessages } from "../messages"
import type { SubscriptionDetail } from "../types"

const FIELDS = [
  { key: "memory", unit: "MB", step: 1 },
  { key: "cpu", unit: null, step: "any" },
  { key: "disk", unit: "GB", step: "any" },
] as const satisfies {
  key: keyof LimitsForm
  unit: string | null
  step: number | "any"
}[]

/** A project's own memory, CPU and disk limits; opens once its details are loaded. */
export function LimitsDialog({
  projectId,
  onClose,
}: {
  projectId: number
  onClose: () => void
}) {
  const { data } = useSubscription(projectId)
  return data ? <Dialog project={data} onClose={onClose} /> : null
}

function Dialog({
  project,
  onClose,
}: {
  project: SubscriptionDetail
  onClose: () => void
}) {
  const { limits: t } = useMessages(subscriptionsMessages)
  const errorMessage = useErrorMessage()
  const mutation = useUpdateLimits()
  const hasPlan = project.plan_id !== null
  // Frozen on open: a background refresh must not change what counts as edited.
  const [initial] = useState(() => toLimitsForm(project.own_limits, hasPlan))
  const [form, setForm] = useState(initial)

  function save() {
    const changes = toLimitChanges(form, initial)
    if (!changes) return onClose()
    mutation.mutate({ id: project.id, changes }, { onSuccess: onClose })
  }

  return (
    <FormDialog
      open
      onOpenChange={(open) => !open && onClose()}
      title={`${t.title} · ${projectName(project)}`}
      description={hasPlan ? t.dialogHintPlan : t.dialogHint}
      submitLabel={t.submit}
      isPending={mutation.isPending}
      error={mutation.isError ? errorMessage(mutation.error) : null}
      onSubmit={save}
    >
      {FIELDS.map(({ key, unit, step }) => (
        <Field key={key}>
          <FieldLabel htmlFor={`limit-${key}`}>{t[key]}</FieldLabel>
          <InputGroup>
            <InputGroupInput
              id={`limit-${key}`}
              type="number"
              inputMode="decimal"
              min={0}
              step={step}
              value={form[key]}
              placeholder={hasPlan ? t.fromPlan : t.unlimited}
              onChange={(event) =>
                setForm({ ...form, [key]: event.target.value })
              }
            />
            <InputGroupAddon align="inline-end">
              <InputGroupText>{unit ?? t.cpuUnit}</InputGroupText>
            </InputGroupAddon>
          </InputGroup>
          <FieldDescription>{t.hints[key]}</FieldDescription>
        </Field>
      ))}
    </FormDialog>
  )
}
