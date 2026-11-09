import { MutationCache, QueryCache, QueryClient } from "@tanstack/react-query"

import { sessionQueryKey } from "@/features/auth"
import { isClientError, isUnauthorized } from "@/lib/api-client"

function handleError(error: unknown) {
  if (isUnauthorized(error)) {
    queryClient.setQueryData(sessionQueryKey, null)
  }
}

export const queryClient = new QueryClient({
  queryCache: new QueryCache({ onError: handleError }),
  mutationCache: new MutationCache({ onError: handleError }),
  defaultOptions: {
    queries: {
      retry: (failureCount, error) => !isClientError(error) && failureCount < 2,
      refetchOnWindowFocus: false,
    },
  },
})
