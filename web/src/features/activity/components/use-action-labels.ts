import { useMonitorCondition } from "@/features/observability"
import { useTermOf } from "@/features/subscriptions"
import { useMessages } from "@/i18n"

import { activityMessages } from "../messages"
import type { ActionEntry } from "../types"

/** Localized labels for log entries, falling back to the raw names. */
export function useActionLabels() {
  const t = useMessages(activityMessages)
  const termOf = useTermOf()
  const actions = {
    project: useMessages(activityMessages, "project").actions,
    subscription: useMessages(activityMessages, "subscription").actions,
  }
  const monitorCondition = useMonitorCondition()

  return {
    /** Target text; alert rules are worded from their stored fields, in the UI language. */
    target: (entry: ActionEntry): string | null => {
      if (entry.target_type === "monitor") {
        const d = entry.detail
        const text = monitorCondition(d.metric, d.threshold, d.duration_minutes)
        if (text) return text
      }
      return entry.target_label ?? entry.target_id
    },
    /** Worded for the record it is about: a log holds projects and subscriptions. */
    action: (entry: ActionEntry): string =>
      actions[termOf(entry.subscription_id)][entry.action] ?? entry.action,
    /**
     * Users and customers show their label (an impersonating admin reads "admin as customer");
     * other kinds show the kind, plus the label when it adds detail.
     */
    actor: (entry: ActionEntry) => {
      if (entry.actor_kind === "user" || entry.actor_kind === "customer") {
        return (
          entry.actor_label || (t.actors[entry.actor_kind] ?? entry.actor_kind)
        )
      }
      const kind = t.actors[entry.actor_kind] ?? entry.actor_kind
      const label = entry.actor_label
      return label && label.toLowerCase() !== entry.actor_kind
        ? `${kind} (${label})`
        : kind
    },
  }
}
