import { useCallback, useMemo } from "react"

import { useIsOperator } from "@/features/auth"
import { RECORD_PATHS } from "@/features/panel-view"
import { useRecordTerm, type RecordTerm } from "@/i18n"

import { useSubscriptions } from "./use-subscriptions"

/** A record without a customer is a project, one with a customer is a subscription. */
export function termOfRecord(record: {
  customer_id: number | null
}): RecordTerm {
  return record.customer_id === null ? "project" : "subscription"
}

/**
 * What the record with an id is called, from the cached list; the open view's term while it is
 * unknown (loading, or deleted). Customers only have subscriptions.
 */
export function useTermOf(): (id: number | null) => RecordTerm {
  const isOperator = useIsOperator()
  const open = useRecordTerm()
  const records = useSubscriptions().data
  const terms = useMemo(
    () => new Map(records?.map((r) => [r.id, termOfRecord(r)])),
    [records]
  )
  return useCallback(
    (id) =>
      isOperator
        ? ((id === null ? undefined : terms.get(id)) ?? open)
        : "subscription",
    [isOperator, open, terms]
  )
}

/** The page of the record with an id, as an app path (without locale). */
export function useRecordPath(): (id: number) => string {
  const termOf = useTermOf()
  return useCallback((id) => `${RECORD_PATHS[termOf(id)]}/${id}`, [termOf])
}
