import type { UseQueryResult } from "@tanstack/react-query"
import type { ReactNode } from "react"

import {
  LoadingSkeleton,
  type SkeletonKind,
} from "@/components/shared/loading-skeleton"
import { QueryError } from "@/components/shared/query-error"

type QueryBoundaryProps<T> = {
  query: UseQueryResult<T>
  /** Shape of the loading placeholder, or a custom one. Default: a table. */
  skeleton?: SkeletonKind | ReactNode
  children: (data: T) => ReactNode
}

/** Loading skeleton, error state with retry, or the content. */
export function QueryBoundary<T>({
  query,
  skeleton = "table",
  children,
}: QueryBoundaryProps<T>) {
  if (query.isPending) {
    return typeof skeleton === "string" ? (
      <LoadingSkeleton kind={skeleton as SkeletonKind} />
    ) : (
      <>{skeleton}</>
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

  return <>{children(query.data)}</>
}
