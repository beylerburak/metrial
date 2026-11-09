import { useQuery } from "@tanstack/react-query"

import { fetchPhpVersions, phpVersionsQueryKey } from "../api"

export function usePhpVersions() {
  return useQuery({
    queryKey: phpVersionsQueryKey,
    queryFn: fetchPhpVersions,
    staleTime: 60_000,
  })
}
