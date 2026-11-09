import { useId, type ReactNode } from "react"
import { Checkbox } from "@/components/ui/checkbox"
import { Field as UiField, FieldTitle } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { Label } from "@/components/ui/label"
import { Textarea } from "@/components/ui/textarea"
import {
  SegmentedControl,
  type SegmentedOption,
} from "@/components/shared/segmented-control"

/** Labelled field: the label wraps the control so they stay associated. */
export function Field({
  label,
  children,
}: {
  label: string
  children: ReactNode
}) {
  return (
    <UiField>
      <Label className="flex-col items-stretch gap-2">
        {label}
        {children}
      </Label>
    </UiField>
  )
}
export function Choice<T extends string>({
  label,
  value,
  options,
  onChange,
}: {
  label: string
  value: T
  options: SegmentedOption<T>[]
  onChange: (v: T) => void
}) {
  return (
    // Same label style and label-to-control gap as `Field` (Label, gap-2), so labels in a row line up.
    <UiField className="gap-2">
      <FieldTitle className="leading-5">{label}</FieldTitle>
      <SegmentedControl
        aria-label={label}
        fullWidth
        value={value}
        options={options}
        onValueChange={onChange}
      />
    </UiField>
  )
}
export function Toggle({
  label,
  value,
  onChange,
}: {
  label: string
  value: boolean
  onChange: (v: boolean) => void
}) {
  const id = useId()
  return (
    <UiField orientation="horizontal">
      <Checkbox
        id={id}
        checked={value}
        onCheckedChange={(v) => onChange(v === true)}
      />
      <Label htmlFor={id}>{label}</Label>
    </UiField>
  )
}
export function NumberField({
  label,
  value,
  onChange,
}: {
  label: string
  value: number
  onChange: (v: number) => void
}) {
  return (
    <Field label={label}>
      <Input
        type="number"
        min={1}
        value={value}
        onChange={(e) => onChange(Number(e.target.value))}
      />
    </Field>
  )
}
export function Lines({
  label,
  value,
  onChange,
}: {
  label: string
  value: string[]
  onChange: (v: string[]) => void
}) {
  return (
    <Field label={label}>
      <Textarea
        value={value.join("\n")}
        onChange={(e) => onChange(e.target.value.split("\n"))}
        onBlur={() => onChange(value.map((s) => s.trim()).filter(Boolean))}
      />
    </Field>
  )
}
/** Form actions: a row at the bottom right of the form's container (secondary first, primary last). */
export function FormFooter({ children }: { children: ReactNode }) {
  return <div className="flex flex-wrap justify-end gap-2">{children}</div>
}
export const compact = (values: string[]) =>
  values.map((s) => s.trim()).filter(Boolean)
