import { QueryError } from "@/components/shared/query-error"
import { Skeleton } from "@/components/ui/skeleton"
import { commonMessages, useMessages } from "@/i18n"

import type { ReactNode } from "react"

import type { useSiteMap } from "../hooks/use-site-map"
import type { SiteMap } from "../types"

/** Loading, error and map states shared by the Overview map and the stack map. */
export function MapBody({
  query,
  children,
}: {
  query: ReturnType<typeof useSiteMap>
  children: (map: SiteMap) => ReactNode
}) {
  const { loading } = useMessages(commonMessages)
  if (query.isPending) {
    return (
      <div role="status" aria-live="polite" aria-busy="true">
        <span className="sr-only">{loading}</span>
        <Skeleton className="h-[280px] w-full rounded-xl border border-gray-alpha-150" />
      </div>
    )
  }
  if (query.isError) {
    return (
      <QueryError
        error={query.error}
        onRetry={() => void query.refetch()}
        retrying={query.isFetching}
      />
    )
  }
  return children(query.data)
}
