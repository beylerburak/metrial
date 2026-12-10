import { FlowMap, type FlowMapProps } from "@/components/shared/flow-map"
import { QueryError } from "@/components/shared/query-error"
import { Skeleton } from "@/components/ui/skeleton"
import { commonMessages, useMessages } from "@/i18n"

import type { useSiteMap } from "../hooks/use-site-map"

type Props = Pick<
  FlowMapProps,
  "nodes" | "edges" | "maxPerRow" | "expandLabel" | "fullscreenTitle"
> & { ariaLabel: string }

/** Loading, error and map states shared by the Overview map and the stack map. */
export function MapBody({
  query,
  build,
}: {
  query: ReturnType<typeof useSiteMap>
  build: (map: NonNullable<typeof query.data>) => Props | null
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
  const props = build(query.data)
  return props ? <FlowMap {...props} /> : null
}
