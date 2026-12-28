import { useRecordTerm, type RecordTerm } from "@/i18n"

/** Where each kind of record lives; the pages below are the same for both. */
export const RECORD_PATHS: Record<RecordTerm, string> = {
  project: "/projects",
  subscription: "/subscriptions",
}

/** The list of the open view's records, as an app path (without locale). */
export function useRecordListPath(): string {
  return RECORD_PATHS[useRecordTerm()]
}
