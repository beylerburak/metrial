import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectSeparator,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"

import { NONE_VALUE } from "../lib/subscription-form"

type Option = { id: number; label: string }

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
      <Select
        // Remount once the options arrive so the default can be selected.
        key={options ? "ready" : "loading"}
        name={name}
        required
        disabled={!options || blocked}
        defaultValue={initial}
      >
        <SelectTrigger id={name}>
          <SelectValue placeholder={placeholder} />
        </SelectTrigger>
        <SelectContent>
          {noneOption ? (
            <>
              <SelectItem value={NONE_VALUE}>{noneOption}</SelectItem>
              {options && options.length > 0 ? <SelectSeparator /> : null}
            </>
          ) : null}
          {options?.map((option) => (
            <SelectItem key={option.id} value={String(option.id)}>
              {option.label}
            </SelectItem>
          ))}
        </SelectContent>
      </Select>
      {description ? <FieldDescription>{description}</FieldDescription> : null}
    </Field>
  )
}
