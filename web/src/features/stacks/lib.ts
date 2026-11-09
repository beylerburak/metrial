import { useCallback } from "react"

import { ApiError } from "@/lib/api-client"
import { useErrorMessage } from "@/lib/use-error-message"

import type { ServiceView } from "./types"

/**
 * Error text for stack calls. Refusals (400) name the offending compose key and build failures
 * (409) carry the build log tail: both show the server's own message.
 */
export function useStackError() {
  const errorMessage = useErrorMessage()
  return useCallback(
    (error: unknown): string =>
      error instanceof ApiError &&
      (error.status === 400 || error.status === 409) &&
      error.message
        ? error.message
        : errorMessage(error),
    [errorMessage]
  )
}

/** `unknown`/`installed` in dev mode, otherwise systemd's ActiveState. */
export function serviceStateKey(service: ServiceView): string {
  const s = service.status
  if (!s || !s.installed) return "notInstalled"
  if (!s.live) return "installed"
  return s.state
}

/** `{state key: count}` for a compact summary of a stack's services. */
export function countStates(services: ServiceView[]): Map<string, number> {
  const counts = new Map<string, number>()
  for (const service of services) {
    const key = serviceStateKey(service)
    counts.set(key, (counts.get(key) ?? 0) + 1)
  }
  return counts
}
