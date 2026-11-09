import { Command as CommandPrimitive } from "cmdk"
import type { LucideIcon } from "lucide-react"
import { SearchIcon } from "lucide-react"
import type { ComponentProps } from "react"

import { cn } from "@/lib/utils"

/*
 * ⌘K rows (docs/ui.md, "Command"). cmdk marks the
 * highlighted item with `aria-selected="true"` (and `data-selected`), so `aria-selected:` and
 * `group-aria-selected:` style it.
 */

export function PaletteInput(
  props: ComponentProps<typeof CommandPrimitive.Input>
) {
  return (
    <div className="group/palette-input flex h-[54px] shrink-0 items-center gap-2.5 border-b px-4">
      <SearchIcon
        aria-hidden
        className="size-[18px] shrink-0 text-secondary group-focus-within/palette-input:text-foreground"
        strokeWidth={1.5}
      />
      <CommandPrimitive.Input
        className="h-[54px] w-full border-none bg-transparent text-sm outline-none placeholder:text-subtle focus-visible:ring-0"
        {...props}
      />
    </div>
  )
}

export function PaletteList({
  className,
  ...props
}: ComponentProps<typeof CommandPrimitive.List>) {
  return (
    <CommandPrimitive.List
      className={cn(
        "no-scrollbar h-[min(416px,calc(80vh-5.375rem))] scroll-py-1.5 overflow-y-auto px-0.5 py-1.5 outline-none",
        className
      )}
      {...props}
    />
  )
}

export function PaletteEmpty(
  props: ComponentProps<typeof CommandPrimitive.Empty>
) {
  return (
    <CommandPrimitive.Empty
      className="py-10 text-center text-sm text-secondary"
      {...props}
    />
  )
}

/** A group with a hairline under it; headings after the first get more room above. */
export function PaletteGroup(
  props: ComponentProps<typeof CommandPrimitive.Group>
) {
  return (
    <CommandPrimitive.Group
      className="border-b p-1 last:border-b-0 **:[[cmdk-group-heading]]:px-2 **:[[cmdk-group-heading]]:pb-1 **:[[cmdk-group-heading]]:text-xs **:[[cmdk-group-heading]]:font-medium **:[[cmdk-group-heading]]:text-secondary not-first:**:[[cmdk-group-heading]]:pt-3.5"
      {...props}
    />
  )
}

type PaletteItemProps = Omit<
  ComponentProps<typeof CommandPrimitive.Item>,
  "children" | "title"
> & {
  icon: LucideIcon
  title: string
  subtitle?: string | null
  /** Shown with ↩ on the highlighted item ("Open", "Go to"). */
  hint: string
}

export function PaletteItem({
  icon: Icon,
  title,
  subtitle,
  hint,
  className,
  ...props
}: PaletteItemProps) {
  return (
    <CommandPrimitive.Item
      className={cn(
        "group flex cursor-pointer items-center gap-3 rounded-[14px] p-1.5 text-sm outline-none not-first:mt-0.5 hover:bg-gray-alpha-50 aria-selected:bg-gray-alpha-100 data-[disabled=true]:pointer-events-none data-[disabled=true]:opacity-50",
        className
      )}
      {...props}
    >
      <span className="flex size-10 shrink-0 items-center justify-center rounded-[10px] bg-gray-alpha-100 group-aria-selected:bg-gray-alpha-150">
        <Icon
          aria-hidden
          className="size-[18px] text-secondary group-aria-selected:text-gray-800"
          strokeWidth={1.5}
        />
      </span>
      <span className="flex max-w-[60%] min-w-0 flex-col">
        <span className="truncate font-medium text-foreground">{title}</span>
        {subtitle ? (
          <span className="truncate text-xs text-secondary">{subtitle}</span>
        ) : null}
      </span>
      <span className="ml-auto hidden shrink-0 items-center gap-2 pr-1.5 group-aria-selected:flex">
        <span className="text-xs font-medium text-secondary">{hint}</span>
        <kbd className="flex h-5 items-center rounded-md border border-gray-alpha-200 bg-background px-1 font-sans text-xs text-secondary">
          ↩
        </kbd>
      </span>
    </CommandPrimitive.Item>
  )
}
