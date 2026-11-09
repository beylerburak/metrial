import { useMessages } from "@/i18n"

import { backupsMessages } from "../messages"
import { planMessages } from "../plan-messages"
import type { PlanInput } from "../plan-types"

const pad = (n: number) => String(n).padStart(2, "0")

/** "HH:MM" of an hour and a minute. */
export const clock = (hour: number, minute: number) =>
  `${pad(hour)}:${pad(minute)}`

/** A plan's schedule and selection in words ("Daily at 03:00", "Panel + all except 2"). */
export function usePlanDescribe() {
  const t = useMessages(planMessages)
  const weekdays = useMessages(backupsMessages).schedule.weekdays

  const schedule = (p: PlanInput) => {
    const at = clock(p.hour, p.minute)
    switch (p.frequency) {
      case "hours":
        return t.schedule.everyHours(p.every_hours, at)
      case "times":
        return t.schedule.times(p.times.join(", "))
      case "daily":
        return t.schedule.daily(at)
      case "weekly":
        return t.schedule.weekly(weekdays[p.weekday - 1] ?? "", at)
      case "monthly":
        return t.schedule.monthly(p.day_of_month, at)
    }
  }

  const scope = (p: PlanInput) => {
    const listed = p.selected.filter((s) => s.listed).length
    const subs =
      p.subscriptions === "all"
        ? t.scope.all
        : p.subscriptions === "except"
          ? t.scope.except(listed)
          : p.subscriptions === "only"
            ? t.scope.only(listed)
            : null
    if (!subs) return p.include_panel ? t.scope.panelOnly : "—"
    return p.include_panel ? t.scope.withPanel(subs) : subs
  }

  return { schedule, scope }
}
