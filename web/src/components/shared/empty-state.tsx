import type { LucideIcon } from "lucide-react"
import { isValidElement, type ReactNode } from "react"

import { cn } from "@/lib/utils"

type EmptyStateProps = {
  /** An icon element (`<DatabaseIcon />`) or a lucide icon component. */
  icon: ReactNode | LucideIcon
  title: ReactNode
  description?: ReactNode
  /** Buttons under the text: one primary create, optionally an outline secondary. */
  action?: ReactNode
  className?: string
}

/**
 * Empty state (docs/ui.md, "Empty state"): a `rounded-xl border
 * bg-gray-alpha-50` box with a 48px icon tile, a semibold title, one muted line and optional
 * actions. Every list shows it through DataView ("nothing yet" with a create action, "No
 * results" with "Clear filters"); use it directly for other empty panels.
 */
export function EmptyState({
  icon,
  title,
  description,
  action,
  className,
}: EmptyStateProps) {
  // Callers pass `<XIcon />` or `XIcon`; render the component at 20px either way.
  const Icon = (isValidElement(icon) ? icon.type : icon) as LucideIcon
  return (
    <div
      className={cn(
        "my-2 flex flex-col items-center rounded-xl border bg-gray-alpha-50 p-5 md:p-6",
        className
      )}
    >
      <div className="mt-2 mb-3 flex size-12 items-center justify-center rounded-xl border bg-background">
        <Icon
          aria-hidden
          strokeWidth={1.5}
          className="size-5 text-foreground"
        />
      </div>
      <p className="text-center font-heading text-md font-semibold text-foreground">
        {title}
      </p>
      {description ? (
        <p className="mt-0.5 max-w-md text-center text-sm font-normal text-secondary">
          {description}
        </p>
      ) : null}
      {action ? (
        <div className="mt-4 mb-2 flex flex-wrap items-center justify-center gap-2">
          {action}
        </div>
      ) : null}
    </div>
  )
}
