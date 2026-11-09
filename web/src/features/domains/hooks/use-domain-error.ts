import { useCallback } from "react"

import { ApiError } from "@/lib/api-client"
import { hasCodeMessage, useErrorMessage } from "@/lib/use-error-message"

/**
 * Localized message for 400/409 plus the server's reason (plan limit, ACME failure, ...),
 * which the generic text alone would hide.
 */
export function useDomainError() {
  const errorMessage = useErrorMessage()
  return useCallback(
    (error: unknown, overrides: Partial<Record<number, string>> = {}) => {
      const text = errorMessage(error, overrides)
      // A known code already says what went wrong, in the user's language.
      if (hasCodeMessage(error)) return text
      if (
        error instanceof ApiError &&
        (error.status === 400 || error.status === 409) &&
        error.message &&
        error.message !== text
      ) {
        return `${text} ${error.message}`
      }
      return text
    },
    [errorMessage]
  )
}
