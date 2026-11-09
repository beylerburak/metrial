import { useQuery } from "@tanstack/react-query"

import { fetchPlans, plansQueryKey } from "../api"

export function usePlans({ enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({ queryKey: plansQueryKey, queryFn: fetchPlans, enabled })
}
