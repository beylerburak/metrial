import { useMessages } from "@/i18n"

import { activityMessages } from "../messages"
import type { ActionEntry } from "../types"

/** Localized labels for log entries, falling back to the raw names. */
export function useActionLabels() {
  const t = useMessages(activityMessages)

  return {
    action: (name: string) => t.actions[name] ?? name,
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
