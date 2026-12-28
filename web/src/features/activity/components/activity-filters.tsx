import type { DataViewFilter } from "@/components/shared/data-view"
import { useSubscriptions } from "@/features/subscriptions"
import { useMessages } from "@/i18n"
import { projectName } from "@/lib/project-name"

import { ACTION_GROUPS } from "../lib"
import { activityMessages } from "../messages"
import type { ActionEntry } from "../types"

const ACTORS = ["user", "customer", "cli", "mcp", "system", "webhook"]

/**
 * Filters of the action log page. Subscription, actor and action are sent to the server (one
 * value each, URL keys `subscription`, `actor`, `action`); result and time are applied to the
 * loaded rows because the API has no parameter for them.
 */
export function useActivityFilters(): DataViewFilter<ActionEntry>[] {
  const t = useMessages(activityMessages)
  const subscriptions = useSubscriptions().data

  return [
    {
      id: "subscription",
      label: t.filters.subscription,
      single: true,
      pinned: true,
      options: (subscriptions ?? []).map((s) => ({
        value: String(s.id),
        label: projectName(s),
      })),
    },
    {
      id: "action",
      label: t.filters.action,
      single: true,
      pinned: true,
      options: ACTION_GROUPS.flatMap((group) => [
        {
          value: `${group.key}.*`,
          label: t.filters.group(t.groups[group.key]),
        },
        ...group.actions.map((name) => ({
          value: `${group.key}.${name}`,
          label: t.actions[`${group.key}.${name}`] ?? `${group.key}.${name}`,
        })),
      ]),
    },
    {
      id: "result",
      label: t.filters.result,
      pinned: true,
      options: [
        { value: "ok", label: t.result.ok },
        { value: "error", label: t.result.error },
      ],
    },
    { id: "date", label: t.filters.date, kind: "date", pinned: true },
    {
      id: "actor",
      label: t.filters.actor,
      single: true,
      options: ACTORS.map((value) => ({ value, label: t.actors[value] })),
    },
  ]
}
