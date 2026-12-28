import type { LucideIcon } from "lucide-react"
import { useId } from "react"

import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group"

export type CardOption<T extends string> = {
  value: T
  icon: LucideIcon
  title: string
  description: string
}

/**
 * Pick one of 2-4 options that each need a line of explanation; the whole card is clickable.
 * `name` puts the value in the form's FormData. For short options use `SegmentedControl`.
 */
export function OptionCards<T extends string>({
  options,
  value,
  onValueChange,
  name,
  "aria-label": label,
}: {
  options: CardOption<T>[]
  value: T
  onValueChange: (value: T) => void
  name?: string
  "aria-label": string
}) {
  const id = useId()
  return (
    <RadioGroup
      value={value}
      onValueChange={(next) => onValueChange(next as T)}
      name={name}
      aria-label={label}
      className="gap-2"
    >
      {options.map(({ value: key, icon: Icon, title, description }) => (
        <label
          key={key}
          htmlFor={`${id}-${key}`}
          className="flex cursor-pointer items-start gap-3 rounded-xl border border-gray-alpha-150 p-4 transition-colors hover:border-gray-alpha-300 has-data-[state=checked]:border-foreground"
        >
          <Icon
            aria-hidden
            className="size-[18px] shrink-0 text-secondary"
            strokeWidth={1.5}
          />
          <span className="flex min-w-0 flex-1 flex-col gap-1">
            <span className="text-sm leading-[18px] font-medium">{title}</span>
            <span className="text-[13px] leading-[18px] text-secondary">
              {description}
            </span>
          </span>
          <RadioGroupItem id={`${id}-${key}`} value={key} />
        </label>
      ))}
    </RadioGroup>
  )
}
