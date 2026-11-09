import { useState } from "react"
import { toast } from "sonner"

import { FormDialog } from "@/components/shared/form-dialog"
import { FieldGroup } from "@/components/ui/field"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { useUpdateSettings } from "../hooks/use-settings"
import { settingsMessages } from "../messages"
import type { Setting, SettingsChanges } from "../types"
import {
  initialValue,
  SECRET_REMOVE,
  SettingField,
  type FieldValue,
} from "./setting-field"

/** Changes against the saved state: only fields the admin touched are sent. */
function changesFor(
  settings: Setting[],
  values: Record<string, FieldValue>
): SettingsChanges {
  const changes: SettingsChanges = {}
  for (const s of settings) {
    const value = values[s.key] ?? ""
    if (s.secret) {
      if (value === SECRET_REMOVE) changes[s.key] = null
      else if (value.trim() !== "") changes[s.key] = value
    } else if (value.trim() !== initialValue(s).trim()) {
      changes[s.key] = value.trim() === "" ? null : value.trim()
    }
  }
  return changes
}

type Props = {
  title: string
  description?: string
  /** The settings this dialog edits, in order. */
  settings: Setting[]
  /** Values to start with for settings that have none saved (e.g. a detected address). */
  prefill?: Record<string, string>
  onClose: () => void
}

/** The form inside: mounted on open, so every opening starts from the saved values. */
function EditForm({ title, description, settings, prefill, onClose }: Props) {
  const t = useMessages(settingsMessages)
  const errorMessage = useErrorMessage()
  const mutation = useUpdateSettings()
  const [values, setValues] = useState<Record<string, FieldValue>>(() =>
    Object.fromEntries(
      settings.map((s) => [s.key, initialValue(s) || (prefill?.[s.key] ?? "")])
    )
  )
  const [revealed, setRevealed] = useState<Record<string, boolean>>({})
  const changes = changesFor(settings, values)

  return (
    <FormDialog
      open
      onOpenChange={(open) => !open && onClose()}
      title={title}
      description={description}
      submitLabel={t.save}
      disabled={Object.keys(changes).length === 0}
      isPending={mutation.isPending}
      error={mutation.isError ? errorMessage(mutation.error) : null}
      onSubmit={() =>
        mutation.mutate(changes, {
          onSuccess: () => {
            toast.success(t.saved)
            onClose()
          },
        })
      }
    >
      <FieldGroup>
        {settings.map((s) => (
          <SettingField
            key={s.key}
            setting={s}
            value={values[s.key] ?? ""}
            revealed={revealed[s.key] ?? false}
            onChange={(value) =>
              setValues((current) => ({ ...current, [s.key]: value }))
            }
            onReveal={(open) =>
              setRevealed((current) => ({ ...current, [s.key]: open }))
            }
          />
        ))}
      </FieldGroup>
    </FormDialog>
  )
}

/**
 * "Change" dialog of a settings row (the row shows the saved
 * value, editing happens in a small modal). Save sends only what changed.
 */
export function SettingsEditDialog({
  open,
  ...props
}: Props & { open: boolean }) {
  return open ? <EditForm {...props} /> : null
}
