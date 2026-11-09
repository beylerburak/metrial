import { Link } from "react-router"

import { useLocalizedPath } from "@/i18n"

import type { ActionEntry } from "../types"

/** Target of an action; links to the subscription unless it was removed. */
export function ActionTarget({ entry }: { entry: ActionEntry }) {
  const localize = useLocalizedPath()
  const label = entry.target_label ?? entry.target_id

  if (!label) return <span className="text-muted-foreground">-</span>

  if (
    entry.subscription_id !== null &&
    entry.action !== "subscription.remove"
  ) {
    return (
      <Link
        to={localize(`/subscriptions/${entry.subscription_id}`)}
        className="rounded-xs outline-none hover:underline kbd:focus-visible:ring-2 kbd:focus-visible:ring-ring/40"
      >
        {label}
      </Link>
    )
  }

  return <span>{label}</span>
}
