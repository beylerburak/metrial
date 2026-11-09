import { Skeleton } from "@/components/ui/skeleton"
import { commonMessages, useMessages } from "@/i18n"

export type SkeletonKind = "table" | "detail" | "section" | "lines"

/** Placeholder in the shape of what is loading; announced once to screen readers. */
export function LoadingSkeleton({
  kind = "table",
  rows = 5,
}: {
  kind?: SkeletonKind
  rows?: number
}) {
  const { loading } = useMessages(commonMessages)

  return (
    <div role="status" aria-live="polite" aria-busy="true">
      <span className="sr-only">{loading}</span>
      {kind === "table" ? <TableSkeleton rows={rows} /> : null}
      {kind === "detail" ? <DetailSkeleton /> : null}
      {kind === "section" ? <SectionSkeleton rows={Math.min(rows, 3)} /> : null}
      {kind === "lines" ? <LinesSkeleton rows={Math.min(rows, 3)} /> : null}
    </div>
  )
}

function TableSkeleton({ rows }: { rows: number }) {
  return (
    <div aria-hidden>
      <div className="flex h-10 items-center gap-6 border-b border-gray-alpha-150">
        <Skeleton className="h-3.5 w-28" />
        <Skeleton className="h-3.5 w-20" />
        <Skeleton className="ml-auto h-3.5 w-16" />
      </div>
      {Array.from({ length: rows }, (_, i) => (
        <div
          key={i}
          className="flex h-12 items-center gap-6 border-b border-gray-alpha-100 last:border-b-0"
        >
          <Skeleton className="h-4 w-40" />
          <Skeleton className="h-4 w-24" />
          <Skeleton className="ml-auto h-4 w-14" />
        </div>
      ))}
    </div>
  )
}

function LinesSkeleton({ rows }: { rows: number }) {
  return (
    <div aria-hidden className="flex flex-col gap-3 py-1">
      {Array.from({ length: rows }, (_, i) => (
        <Skeleton
          key={i}
          className={i === rows - 1 ? "h-4 w-1/2" : "h-4 w-full"}
        />
      ))}
    </div>
  )
}

function SectionSkeleton({ rows }: { rows: number }) {
  return (
    <div aria-hidden className="flex flex-col gap-3">
      <Skeleton className="h-4 w-32" />
      <div className="divide-y divide-gray-alpha-100 rounded-card-outer border border-gray-alpha-150">
        {Array.from({ length: rows }, (_, i) => (
          <div key={i} className="flex min-h-12 items-center gap-6 px-4 py-3">
            <Skeleton className="h-4 w-32" />
            <Skeleton className="h-4 w-48" />
          </div>
        ))}
      </div>
    </div>
  )
}

function DetailSkeleton() {
  return (
    <div aria-hidden className="flex flex-col gap-8">
      <div className="flex gap-4 border-b border-gray-alpha-150 pb-2">
        <Skeleton className="h-4 w-20" />
        <Skeleton className="h-4 w-20" />
      </div>
      <SectionSkeleton rows={3} />
      <SectionSkeleton rows={2} />
    </div>
  )
}
