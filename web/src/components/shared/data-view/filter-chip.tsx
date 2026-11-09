import { PlusIcon } from "lucide-react"
import { useState, type KeyboardEvent, type ReactNode } from "react"

import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from "@/components/ui/popover"
import { cn } from "@/lib/utils"

type FilterChipProps = {
  label: string
  /** Selected value shown after the label; the chip is "active" when set. */
  value?: string | null
  /** Called by the x icon of an active chip. */
  onClear: () => void
  /** Accessible name of the x icon. */
  clearLabel: string
  /** Popover content; call `close()` after a selection. */
  children: (close: () => void) => ReactNode
  contentClassName?: string
}

/**
 * Filter chip: `h-6 rounded-lg border text-xs font-medium`,
 * a + icon that turns into an x when a value is set, the label, then the value. Opens a popover.
 */
export function FilterChip({
  label,
  value,
  onClear,
  clearLabel,
  children,
  contentClassName,
}: FilterChipProps) {
  const [open, setOpen] = useState(false)
  const active = Boolean(value)

  function onKeyDown(event: KeyboardEvent<HTMLElement>) {
    if (event.target !== event.currentTarget) return
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault()
      setOpen((current) => !current)
    }
  }

  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <div
          role="button"
          tabIndex={0}
          onKeyDown={onKeyDown}
          className="flex h-6 max-w-full cursor-pointer items-center justify-center rounded-lg border bg-background px-[3px] text-xs font-medium whitespace-nowrap text-foreground focus-ring transition-colors duration-200 select-none hover:bg-gray-alpha-50 active:bg-gray-alpha-100 data-[state=open]:bg-gray-alpha-50"
        >
          <span
            role={active ? "button" : undefined}
            aria-label={active ? clearLabel : undefined}
            onClick={
              active
                ? (event) => {
                    event.stopPropagation()
                    onClear()
                  }
                : undefined
            }
            className="relative flex size-4 items-center justify-center rounded-full text-secondary"
          >
            <PlusIcon
              strokeWidth={1.5}
              className={cn(
                "size-3.5 transition-transform duration-200",
                active && "rotate-45"
              )}
            />
          </span>
          <span className="shrink-0 pr-1 pl-0.5">{label}</span>
          {active ? (
            <span className="mr-0.5 max-w-48 truncate border-l pr-1 pl-1.5 text-secondary">
              {value}
            </span>
          ) : null}
        </div>
      </PopoverTrigger>
      <PopoverContent
        align="start"
        className={cn("w-64 gap-0 p-0", contentClassName)}
      >
        {children(() => setOpen(false))}
      </PopoverContent>
    </Popover>
  )
}
