import type { ReactNode } from "react"

import { cn } from "@/lib/utils"

export type MetadataItem = {
  label: string
  value: ReactNode
  /** Spans the whole row (long values such as notes). */
  wide?: boolean
}

/**
 * Read-only key/value overview of a record (subscription, customer): a header with an optional
 * title and actions (one "Edit" for the whole group), then a grid of label (`13px secondary`)
 * over value (`text-sm foreground`), one column on phones, two on tablets, three on wide screens.
 */
export function MetadataSection({
  title,
  actions,
  items,
  className,
}: {
  title?: string
  actions?: ReactNode
  items: MetadataItem[]
  className?: string
}) {
  return (
    <section className={cn("flex min-w-0 flex-col gap-4", className)}>
      {title || actions ? (
        <header className="flex min-h-9 flex-wrap items-center justify-between gap-x-4 gap-y-2">
          {title ? (
            <h2 className="text-md font-medium text-foreground">{title}</h2>
          ) : (
            <span />
          )}
          {actions ? (
            <div className="flex items-center gap-2">{actions}</div>
          ) : null}
        </header>
      ) : null}
      <dl className="m-0 grid grid-cols-1 gap-x-8 gap-y-5 sm:grid-cols-2 lg:grid-cols-3">
        {items.map((item) => (
          <div
            key={item.label}
            className={cn(
              "flex min-w-0 flex-col gap-1",
              item.wide && "sm:col-span-2 lg:col-span-3"
            )}
          >
            <dt className="text-[13px] leading-[18px] text-secondary">
              {item.label}
            </dt>
            <dd className="m-0 min-w-0 text-sm break-words text-foreground">
              {item.value}
            </dd>
          </div>
        ))}
      </dl>
    </section>
  )
}
