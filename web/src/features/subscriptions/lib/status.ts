import { daysUntil } from "@/lib/dates"

import type { DisplayStatus, Subscription } from "../types"

/** Days before the end at which the UI (and the server's notification) warns. */
export const EXPIRY_WARNING_DAYS = 7

export function displayStatus(
  s: Pick<Subscription, "status" | "suspend_reason">
): DisplayStatus {
  if (s.status === "active") return "active"
  return s.suspend_reason === "expired" ? "expired" : "suspended"
}

/** Days left in the term while it ends within a week, else null. */
export function expiringInDays(
  s: Pick<Subscription, "status" | "ends_at">
): number | null {
  if (s.status !== "active" || !s.ends_at) return null
  const days = daysUntil(s.ends_at)
  return days >= 0 && days <= EXPIRY_WARNING_DAYS ? days : null
}
