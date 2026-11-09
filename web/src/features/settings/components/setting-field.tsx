import { useId } from "react"

import { SegmentedControl } from "@/components/shared/segmented-control"
import { Button } from "@/components/ui/button"
import {
  Field,
  FieldDescription,
  FieldLabel,
  FieldTitle,
} from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { useMessages } from "@/i18n"

import { settingsMessages } from "../messages"
import type { Setting } from "../types"

/** What the form holds for one setting: the typed text, or for secrets a pending action. */
export type FieldValue = string

/** `""` for a secret means untouched, `REMOVE` clears it, anything else replaces it. */
export const SECRET_REMOVE = "\u0000remove"

const INPUT_TYPES: Record<string, string> = {
  url: "url",
  email: "email",
  number: "number",
}

/** The value a field starts with: only the panel's own override is editable text. */
export function initialValue(setting: Setting): FieldValue {
  if (setting.secret) return ""
  if (setting.kind === "select") {
    return setting.value ?? setting.default ?? setting.options?.[0] ?? ""
  }
  return setting.source === "db" ? (setting.value ?? "") : ""
}

/**
 * One field of a settings form: label, input, one-line hint. Values from the server environment
 * show as the placeholder with "From the server environment" and can be overridden. Secrets show
 * as set / not set with a "Change" action that reveals an empty password field.
 */
export function SettingField({
  setting,
  value,
  revealed,
  onChange,
  onReveal,
}: {
  setting: Setting
  value: FieldValue
  /** Secrets: whether the empty password input is showing. */
  revealed: boolean
  onChange: (value: FieldValue) => void
  onReveal: (revealed: boolean) => void
}) {
  const t = useMessages(settingsMessages)
  const id = useId()
  const text = t.fields[setting.key]
  const label = text?.label ?? setting.key
  const fromEnv = setting.source === "env"
  const hint = fromEnv ? t.fromEnv : (text?.description ?? "")

  if (setting.secret) {
    const removing = value === SECRET_REMOVE
    return (
      <Field>
        <FieldTitle>{label}</FieldTitle>
        {revealed ? (
          <div className="flex gap-2">
            <Input
              id={id}
              type="password"
              aria-label={label}
              value={removing ? "" : value}
              autoComplete="new-password"
              autoFocus
              onChange={(event) => onChange(event.target.value)}
            />
            <Button
              type="button"
              variant="outline"
              onClick={() => {
                onChange("")
                onReveal(false)
              }}
            >
              {t.cancel}
            </Button>
          </div>
        ) : (
          <div className="flex min-h-10 flex-wrap items-center gap-x-3 gap-y-1 text-sm">
            <span
              className={
                removing || !setting.is_set ? "text-muted-foreground" : ""
              }
            >
              {removing
                ? t.secretRemoving
                : setting.is_set
                  ? t.secretSet
                  : t.secretNotSet}
            </span>
            <Button
              type="button"
              variant="outline"

              onClick={() => onReveal(true)}
            >
              {setting.is_set ? t.change : t.set}
            </Button>
            {setting.is_set && setting.source === "db" && !removing ? (
              <Button
                type="button"
                variant="ghost"

                onClick={() => onChange(SECRET_REMOVE)}
              >
                {t.remove}
              </Button>
            ) : null}
          </div>
        )}
        <FieldDescription>{hint}</FieldDescription>
      </Field>
    )
  }

  if (setting.kind === "select" && setting.options) {
    return (
      <Field>
        <FieldTitle>{label}</FieldTitle>
        <SegmentedControl
          aria-label={label}
          fullWidth
          value={value}
          onValueChange={onChange}
          options={setting.options.map((option) => ({
            value: option,
            label: t.options[option] ?? option,
          }))}
        />
        <FieldDescription>{hint}</FieldDescription>
      </Field>
    )
  }

  const placeholder = setting.env_value ?? setting.default ?? ""
  return (
    <Field>
      <FieldLabel htmlFor={id}>{label}</FieldLabel>
      <Input
        id={id}
        type={INPUT_TYPES[setting.kind] ?? "text"}
        value={value}
        placeholder={placeholder}
        autoComplete="off"
        onChange={(event) => onChange(event.target.value)}
      />
      <FieldDescription>{hint}</FieldDescription>
    </Field>
  )
}
