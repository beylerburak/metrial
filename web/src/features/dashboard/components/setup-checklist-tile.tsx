import { CheckIcon, ChevronRightIcon, CircleHelpIcon } from "lucide-react"
import { useState } from "react"
import { Link } from "react-router"

import { DashboardTile } from "@/components/shared/dashboard-tile"
import { TickParts } from "@/components/shared/tick-scale"
import { Button } from "@/components/ui/button"
import { useCurrentUser, useIsAdmin } from "@/features/auth"
import { useLocalizedPath, useMessages } from "@/i18n"
import { cn } from "@/lib/utils"

import { useSetupChecklist } from "../hooks/use-dashboard"
import { dashboardMessages } from "../messages"

/** The dismissal is per user and per set of undone steps: a new undone step shows it again. */
function hiddenKey(userId: number): string {
  return `metrial.checklist.hidden.${userId}`
}

function readHidden(userId: number): string | null {
  try {
    return localStorage.getItem(hiddenKey(userId))
  } catch {
    return null
  }
}

/**
 * "Finish setting up": the safety basics of a running server from its real state, shown to the
 * admin while at least one step is not done (unknown steps are listed muted and not counted).
 * One row per step: marker, title with a one-line hint, and the fix button on the right.
 */
export function SetupChecklistTile() {
  const t = useMessages(dashboardMessages).checklist
  const localize = useLocalizedPath()
  const isAdmin = useIsAdmin()
  const user = useCurrentUser()
  const checklist = useSetupChecklist(isAdmin)
  const [hidden, setHidden] = useState(() => readHidden(user.id))

  const steps = checklist.data?.steps ?? []
  const undone = steps
    .filter((s) => s.done === false)
    .map((s) => s.id)
    .sort()
    .join(",")
  if (!isAdmin || undone === "" || hidden === undone) return null

  const known = steps.filter((s) => s.done !== null)
  const done = known.filter((s) => s.done).length
  const percent = known.length === 0 ? 0 : (done / known.length) * 100

  function hide() {
    try {
      localStorage.setItem(hiddenKey(user.id), undone)
    } catch {
      // Private mode: hidden for this visit only.
    }
    setHidden(undone)
  }

  return (
    <DashboardTile
      title={t.title}
      value={t.progress(done, known.length)}
      actions={
        <Button variant="ghost" size="xs" onClick={hide}>
          {t.hide}
        </Button>
      }
    >
      <div
        role="meter"
        aria-label={t.title}
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={Math.round(percent)}
        aria-valuetext={t.progress(done, known.length)}
      >
        <TickParts
          segments={[
            { key: "done", value: done, className: "bg-foreground" },
            {
              key: "open",
              value: known.length - done,
              className: "bg-gray-alpha-150",
            },
          ]}
        />
      </div>
      <ul className="mt-4 flex flex-col gap-2">
        {steps.map((s) => {
          const text = t.steps[s.id]
          if (!text) return null
          const isDone = s.done === true
          const Marker = isDone
            ? CheckIcon
            : s.done === null
              ? CircleHelpIcon
              : ChevronRightIcon
          return (
            <li key={s.id} className="flex items-center gap-3">
              <span
                className={cn(
                  "flex size-6 shrink-0 items-center justify-center rounded-full border",
                  isDone
                    ? "border-foreground bg-foreground text-background"
                    : "border-gray-alpha-200 bg-gray-alpha-100 text-secondary"
                )}
              >
                <Marker aria-hidden strokeWidth={1.5} className="size-3.5" />
              </span>
              <div className="min-w-0 flex-1">
                <p
                  className={cn(
                    "text-sm font-medium",
                    isDone ? "text-secondary line-through" : "text-foreground"
                  )}
                >
                  {text.title}
                </p>
                {isDone ? null : (
                  <p className="truncate text-[13px] text-secondary">
                    {text.hint}
                  </p>
                )}
              </div>
              {s.done === false ? (
                <Button asChild variant="outline" size="sm">
                  <Link to={localize(s.fix)}>{t.fix}</Link>
                </Button>
              ) : null}
            </li>
          )
        })}
      </ul>
    </DashboardTile>
  )
}
