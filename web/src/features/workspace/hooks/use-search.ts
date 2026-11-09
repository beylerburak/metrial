import { keepPreviousData, useQuery } from "@tanstack/react-query"
import { useEffect, useState } from "react"

import { fetchSearch, searchQueryKey } from "../api"

const DEBOUNCE_MS = 150

/** Server search for the command menu; waits for typing to pause. */
export function useSearch(term: string) {
  const [debounced, setDebounced] = useState(term.trim())
  useEffect(() => {
    const id = window.setTimeout(() => setDebounced(term.trim()), DEBOUNCE_MS)
    return () => window.clearTimeout(id)
  }, [term])

  const query = useQuery({
    queryKey: [...searchQueryKey, debounced],
    queryFn: () => fetchSearch(debounced),
    enabled: debounced.length > 0,
    placeholderData: keepPreviousData,
    staleTime: 10_000,
  })
  return { ...query, term: debounced }
}
