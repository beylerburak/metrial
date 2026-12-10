import { useState } from "react"
import { Link } from "react-router"

import { DashboardTile } from "@/components/shared/dashboard-tile"
import { Step, Steps } from "@/components/shared/get-started"
import { Button } from "@/components/ui/button"
import { useCurrentUser, useIsAdmin } from "@/features/auth"
import { useLocalizedPath, useMessages } from "@/i18n"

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
        className="mt-3 h-1.5 w-full overflow-hidden rounded-full bg-gray-alpha-100"
      >
        <div
          className="h-full rounded-full bg-foreground transition-[width]"
          style={{ width: `${Math.max(percent, percent > 0 ? 2 : 0)}%` }}
        />
      </div>
      <Steps className="gap-y-4 pt-5">
        {steps.map((s) => {
          const text = t.steps[s.id]
          if (!text) return null
          return (
            <Step
              key={s.id}
              title={text.title}
              description={s.done === true ? undefined : text.hint}
              done={s.done === true}
              unknown={s.done === null}
              action={
                s.done === false ? (
                  <Button asChild variant="outline" size="sm">
                    <Link to={localize(s.fix)}>{t.fix}</Link>
                  </Button>
                ) : undefined
              }
            />
          )
        })}
      </Steps>
    </DashboardTile>
  )
}
