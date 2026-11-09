import { useCallback } from "react"

import { useMessages } from "@/i18n"

import { checkMessages } from "../check-messages"
import type { DoctorCheck } from "../types"

/**
 * Localized message and hint of a doctor check: the dictionary entry of its `key`, else the
 * server's English `message` and `hint`.
 */
export function useCheckText() {
  const dictionary = useMessages(checkMessages)
  return useCallback(
    (check: DoctorCheck) => {
      const entry = check.key ? dictionary[check.key] : undefined
      const params = check.params ?? {}
      return {
        message: entry ? entry.message(params) : check.message,
        hint: entry?.hint ? entry.hint(params) : check.hint,
      }
    },
    [dictionary]
  )
}
