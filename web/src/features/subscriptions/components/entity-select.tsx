import { Combobox } from "@/components/ui/combobox"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"

import { NONE_VALUE } from "../lib/subscription-form"

type Option = { id: number; label: string; hint?: string }

type EntitySelectProps = {
  name: string
  label: string
  placeholder: string
  /** Shown when the list is empty (and there is no `noneOption`). */
  emptyHint?: string
  options: Option[] | undefined
  /** A number selects that option; `null` selects the none option. */
  defaultValue?: number | null
  /** Shown under the field when the list is not empty. */
  hint?: string
  /** Label of a first "none" option submitted as `NONE_VALUE`; keeps an empty list usable. */
  noneOption?: string
  /** Controlled value (`""` = nothing picked), with `onValueChange`; else `defaultValue` applies. */
  value?: string
  onValueChange?: (value: string) => void
}

export function EntitySelect({
  name,
  label,
  placeholder,
  emptyHint,
  options,
  defaultValue,
  hint,
  noneOption,
  value,
  onValueChange,
}: EntitySelectProps) {
  const isEmpty = options !== undefined && options.length === 0
  const blocked = isEmpty && !noneOption
  const description = blocked ? emptyHint : hint
  const initial =
    defaultValue === undefined
      ? undefined
      : defaultValue === null
        ? noneOption
          ? NONE_VALUE
          : undefined
        : String(defaultValue)

  return (
    <Field>
      <FieldLabel htmlFor={name}>{label}</FieldLabel>
      <Combobox
        // Remount once the options arrive so the default can be selected.
        key={options ? "ready" : "loading"}
        id={name}
        name={name}
        required
        disabled={!options || blocked}
        defaultValue={initial}
        value={value}
        onValueChange={onValueChange}
        placeholder={placeholder}
        pinned={
          noneOption ? { value: NONE_VALUE, label: noneOption } : undefined
        }
        options={(options ?? []).map((option) => ({
          value: String(option.id),
          label: option.label,
          hint: option.hint,
        }))}
      />
      {description ? <FieldDescription>{description}</FieldDescription> : null}
    </Field>
  )
}
