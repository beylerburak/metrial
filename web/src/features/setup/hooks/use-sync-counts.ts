import { useQueryClient } from "@tanstack/react-query"
import { useEffect } from "react"

import { setupQueryKey } from "../api"

/**
 * Re-reads the setup status when a list the wizard counts (plans, customers) changed size, e.g.
 * after a create in the plans/customers side peek.
 */
export function useSyncCounts(live: number | undefined, known: number) {
  const client = useQueryClient()
  useEffect(() => {
    if (live !== undefined && live !== known) {
      void client.invalidateQueries({ queryKey: setupQueryKey })
    }
  }, [client, live, known])
}
