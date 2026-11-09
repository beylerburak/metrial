import { useInfiniteQuery } from "@tanstack/react-query"

import { actionsFilterKey, fetchActions } from "../api"
import type { ActionFilters } from "../types"

/** Action log, newest first; `fetchNextPage` loads the next older page via the `before` cursor. */
export function useActions(filters: ActionFilters) {
  return useInfiniteQuery({
    queryKey: actionsFilterKey(filters),
    queryFn: ({ pageParam }) => fetchActions(filters, pageParam),
    initialPageParam: undefined as number | undefined,
    getNextPageParam: (last) => last.next_before ?? undefined,
  })
}
