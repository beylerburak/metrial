import { Field, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"

type NumberFieldProps = {
  name: string
  label: string
  defaultValue: number
  /** `"any"` allows fractions (e.g. GB sizes); default whole numbers. */
  step?: number | "any"
}

/** Required non-negative number input with a label; `name` doubles as the id. */
export function NumberField({
  name,
  label,
  defaultValue,
  step,
}: NumberFieldProps) {
  return (
    <Field>
      <FieldLabel htmlFor={name}>{label}</FieldLabel>
      <Input
        id={name}
        name={name}
        type="number"
        min={0}
        step={step}
        defaultValue={defaultValue}
        required
      />
    </Field>
  )
}
