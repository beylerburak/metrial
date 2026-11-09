import { useCallback } from "react"

import { commonMessages, errorCodeMessages, useMessages } from "@/i18n"
import { ApiError } from "@/lib/api-client"

type StatusMessages = Partial<Record<number, string>>

/** Codes too generic to beat the caller's context text (e.g. "a plan with this name exists"). */
const CONTEXT_FIRST = new Set(["already_exists"])

/** Whether the error carries a code with its own localized text. */
export function hasCodeMessage(error: unknown): error is ApiError {
  return (
    error instanceof ApiError &&
    !!error.code &&
    !CONTEXT_FIRST.has(error.code) &&
    Object.hasOwn(errorCodeMessages.en, error.code)
  )
}

/**
 * Returns a function that turns an API error into a localized, user-facing message:
 * the text for its stable `code`, else the caller's text for the status, else the server's
 * own reason (400/409), else the generic text for the status.
 */
export function useErrorMessage() {
  const { errors } = useMessages(commonMessages)
  const codes = useMessages(errorCodeMessages)

  return useCallback(
    (error: unknown, overrides: StatusMessages = {}): string => {
      if (!(error instanceof ApiError)) {
        return errors.network
      }
      const text =
        error.code && Object.hasOwn(codes, error.code)
          ? codes[error.code]
          : undefined
      const codeText =
        typeof text === "function"
          ? error.limit !== undefined || error.params
            ? text(error.limit ?? 0, error.params ?? {})
            : undefined
          : text
      if (codeText && hasCodeMessage(error)) return codeText
      const override = overrides[error.status]
      if (override) return override
      if (codeText) return codeText
      if ((error.status === 400 || error.status === 409) && error.message) {
        return error.message
      }
      const defaults: StatusMessages = errors
      return defaults[error.status] ?? error.message
    },
    [errors, codes]
  )
}
