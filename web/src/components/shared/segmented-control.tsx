import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group"
import { cn } from "@/lib/utils"

export type SegmentedOption<T extends string> = {
  value: T
  label: React.ReactNode
  disabled?: boolean
}

type SegmentedControlProps<T extends string> = {
  value: T
  onValueChange: (value: T) => void
  options: SegmentedOption<T>[]
  /** Accessible name when no visible label is associated. */
  "aria-label"?: string
  "aria-labelledby"?: string
  id?: string
  /** Form field name: renders a hidden input so FormData sees the value. */
  name?: string
  /** `default`/`md` match `Input` and the default `Button` (h-9), `sm` small buttons (h-8). */
  size?: "default" | "md" | "sm"
  /** Stretch the track and share the width evenly between segments. */
  fullWidth?: boolean
  disabled?: boolean
  className?: string
}

/**
 * Single-select, never-empty switch for 2-5 short options: "muted-pill" tabs
 * (gray-75 track, 4px padding, the active segment a bordered background pill). Use `Select`
 * for longer or dynamic lists.
 */
export function SegmentedControl<T extends string>({
  value,
  onValueChange,
  options,
  name,
  size = "default",
  fullWidth,
  disabled,
  className,
  ...aria
}: SegmentedControlProps<T>) {
  return (
    <>
      <ToggleGroup
        type="single"
        // Any non-zero spacing: spacing 0 is the joined-button layout whose rounded-none/first/last
        // radius rules would override the segment radius below. The gap is set by className.
        spacing={1}
        value={value}
        disabled={disabled}
        // Radix reports "" when the active item is clicked again: ignore it.
        onValueChange={(next) => next && onValueChange(next as T)}
        data-slot="segmented-control"
        data-size={size}
        className={cn(
          "no-scrollbar inline-flex max-w-full items-center justify-start gap-0 overflow-x-auto overflow-y-hidden bg-gray-75 p-1 text-secondary",
          size === "sm" ? "h-8 rounded-lg" : "h-9 rounded-[10px]",
          fullWidth ? "flex w-full" : "w-fit!",
          className
        )}
        {...aria}
      >
        {options.map((option) => (
          <ToggleGroupItem
            key={option.value}
            value={option.value}
            disabled={option.disabled}
            className={cn(
              "h-full min-w-0 flex-1 rounded-[7px] border border-transparent px-3 text-sm font-medium text-secondary shadow-none focus-ring transition-colors hover:bg-gray-alpha-50 hover:text-foreground",
              "data-[state=on]:border-border data-[state=on]:bg-background data-[state=on]:text-foreground data-[state=on]:hover:bg-background",
              size === "sm" && "rounded-[5px] px-2.5 text-xm",
              fullWidth ? "max-sm:flex-auto max-sm:px-1.5" : "flex-none"
            )}
          >
            {option.label}
          </ToggleGroupItem>
        ))}
      </ToggleGroup>
      {name && <input type="hidden" name={name} value={value} />}
    </>
  )
}
