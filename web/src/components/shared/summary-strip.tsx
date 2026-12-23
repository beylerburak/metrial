import type { ReactNode } from "react"

import { cn } from "@/lib/utils"

export type SummaryItem = {
  label: string
  /** Short value; truncated when too long. Links are fine. */
  value: ReactNode
  /** Extra classes for the cell, e.g. `flex-[1.5]` to give a long value more room. */
  className?: string
}

/**
 * Key facts at the top of a detail page's overview (docs/ui.md): one bordered container, label
 * and value cells side by side with vertical dividers, wrapping to more rows on narrow screens.
 * Dividers come from a left+top border on every cell with the first row and column clipped.
 */
export function SummaryStrip({
  items,
  className,
  ...props
}: {
  items: SummaryItem[]
  className?: string
} & Omit<React.ComponentProps<"dl">, "children">) {
  return (
    <div
      className={cn(
        "overflow-hidden rounded-xl border border-gray-alpha-150",
        className
      )}
    >
      <dl className="-mt-px -ml-px flex flex-wrap" {...props}>
        {items.map((item) => (
          <div
            key={item.label}
            className={cn(
              "flex min-w-[45%] flex-1 flex-col gap-1 border-t border-l border-gray-alpha-150 px-4 py-3 sm:min-w-32",
              item.className
            )}
          >
            <dt className="text-[13px] font-normal text-secondary">
              {item.label}
            </dt>
            <dd className="m-0 min-w-0 truncate text-sm">{item.value}</dd>
          </div>
        ))}
      </dl>
    </div>
  )
}
