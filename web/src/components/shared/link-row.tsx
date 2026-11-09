import type { LucideIcon } from "lucide-react"
import { ChevronRightIcon } from "lucide-react"
import type { ReactNode } from "react"
import { Link } from "react-router"

import { cn } from "@/lib/utils"

/**
 * A row that opens another page, list-row look: a 36px bordered icon tile, title
 * (`text-sm font-medium`) over one muted line, a chevron at the end; `rounded-xl` hover surface
 * (`gray-alpha-50`) that bleeds 8px past the content edge. For settings landings and link lists.
 */
export function LinkRow({
  to,
  icon: Icon,
  title,
  description,
  className,
}: {
  to: string
  icon: LucideIcon
  title: ReactNode
  description?: ReactNode
  className?: string
}) {
  return (
    <Link
      to={to}
      className={cn(
        "group/link-row -mx-2 flex h-16 items-center gap-3 rounded-xl px-2 focus-ring transition-colors duration-75 hover:bg-gray-alpha-50 active:bg-gray-alpha-100",
        className
      )}
    >
      <span className="center size-9 shrink-0 rounded-[10px] border border-gray-alpha-150 bg-background text-secondary transition-colors group-hover/link-row:text-foreground">
        <Icon aria-hidden strokeWidth={1.5} className="size-[18px]" />
      </span>
      <span className="flex min-w-0 flex-1 flex-col">
        <span className="truncate text-sm font-medium text-foreground">
          {title}
        </span>
        {description ? (
          <span className="truncate text-[13px] leading-[18px] font-normal text-secondary">
            {description}
          </span>
        ) : null}
      </span>
      <ChevronRightIcon
        aria-hidden
        strokeWidth={1.5}
        className="size-4 shrink-0 text-subtle transition-transform duration-150 group-hover/link-row:translate-x-0.5 group-hover/link-row:text-secondary"
      />
    </Link>
  )
}
