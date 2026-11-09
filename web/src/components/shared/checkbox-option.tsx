import { useId, type ReactNode } from "react"

import { Checkbox } from "@/components/ui/checkbox"
import { cn } from "@/lib/utils"

/**
 * Checkbox with a title and a muted description, the whole row clickable
 * "Select events to listen to" in the Add endpoint dialog): `rounded-[10px] p-1 -m-1`, hover
 * `bg-gray-alpha-100`. Stack several with `flex flex-col gap-4`.
 */
export function CheckboxOption({
  checked,
  onCheckedChange,
  title,
  description,
  disabled,
  className,
}: {
  checked: boolean
  onCheckedChange: (checked: boolean) => void
  title: ReactNode
  description?: ReactNode
  disabled?: boolean
  className?: string
}) {
  const id = useId()
  return (
    <label
      htmlFor={id}
      className={cn(
        "-m-1 flex cursor-pointer items-start space-x-3 rounded-[10px] p-1 text-left transition-colors duration-75 hover:bg-gray-alpha-100 has-disabled:cursor-not-allowed has-disabled:opacity-50 has-disabled:hover:bg-transparent",
        className
      )}
    >
      <Checkbox
        id={id}
        checked={checked}
        disabled={disabled}
        onCheckedChange={(value) => onCheckedChange(value === true)}
        className="mt-0.5"
      />
      <div className="flex-1 space-y-1">
        <p className="text-sm font-medium text-foreground">{title}</p>
        {description ? (
          <p className="text-sm font-normal whitespace-normal text-secondary">
            {description}
          </p>
        ) : null}
      </div>
    </label>
  )
}
