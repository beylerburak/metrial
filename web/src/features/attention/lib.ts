import type { Attention } from "./types"

/**
 * Where an item is fixed, as an app path (without locale): the subscription's tab, the
 * activity log for failed provisioning (`/activity` is the action log for admins and staff).
 */
export function attentionPath(a: Attention): string {
  if (a.kind === "subscription.provision_failed") {
    return "/activity?action=subscription.create"
  }
  if (a.subscription_id === null) return "/activity"
  const base = `/subscriptions/${a.subscription_id}`
  return a.tab && a.tab !== "overview" ? `${base}?tab=${a.tab}` : base
}
