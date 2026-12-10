import { SectionHeader } from "@/components/shared/section-card"
import { cn } from "@/lib/utils"

import type { DetailRow } from "../lib/details"

/** Label/value rows of a node, sized for the 400px inspector. */
export function NodeDetails({
  title,
  rows,
}: {
  title: string
  rows: DetailRow[]
}) {
  if (rows.length === 0) return null
  return (
    <section className="flex min-w-0 flex-col gap-3">
      <SectionHeader title={title} />
      <dl className="m-0 divide-y divide-gray-alpha-150 rounded-xl border border-gray-alpha-150">
        {rows.map((row) => (
          <div
            key={row.label}
            className="flex items-baseline justify-between gap-4 px-4 py-2.5 text-sm"
          >
            <dt className="shrink-0 text-secondary">{row.label}</dt>
            <dd
              className={cn(
                "m-0 min-w-0 text-right break-words text-foreground",
                !row.plain && "tabular-nums"
              )}
            >
              {row.value}
            </dd>
          </div>
        ))}
      </dl>
    </section>
  )
}
