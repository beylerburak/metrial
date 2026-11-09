import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import { Switch } from "@/components/ui/switch"

/** A labelled switch row; uncontrolled with `defaultChecked`, controlled with `checked`. */
export function Toggle({
  id,
  name,
  label,
  hint,
  defaultChecked,
  checked,
  onCheckedChange,
}: {
  id: string
  name?: string
  label: string
  hint: string
  defaultChecked?: boolean
  checked?: boolean
  onCheckedChange?: (checked: boolean) => void
}) {
  return (
    <Field
      orientation="horizontal"
      className="items-center justify-between gap-6"
    >
      <div className="flex flex-col gap-1">
        <FieldLabel htmlFor={id}>{label}</FieldLabel>
        <FieldDescription>{hint}</FieldDescription>
      </div>
      <Switch
        id={id}
        name={name}
        defaultChecked={defaultChecked}
        checked={checked}
        onCheckedChange={onCheckedChange}
      />
    </Field>
  )
}
