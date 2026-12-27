import { useNavigate } from "react-router"
import { toast } from "sonner"

import { Page } from "@/components/shared/page"
import { LoadingSkeleton } from "@/components/shared/loading-skeleton"
import { QueryBoundary } from "@/components/shared/query-boundary"
import { Button } from "@/components/ui/button"
import { usePanelView } from "@/features/panel-view"
import { useLocalizedPath, useMessages } from "@/i18n"
import { useFormatters } from "@/lib/use-formatters"

import { SetupWizard } from "../components/setup-wizard"
import { useDismissSetup, useReopenSetup, useSetup } from "../hooks/use-setup"
import { forOwnView } from "../lib/wizard"
import { setupMessages } from "../messages"
import type { SetupStatus } from "../types"

function HeaderAction({ status }: { status: SetupStatus }) {
  const t = useMessages(setupMessages)
  const navigate = useNavigate()
  const localize = useLocalizedPath()
  const dismiss = useDismissSetup()
  const reopen = useReopenSetup()

  if (status.show) {
    return (
      <Button
        variant="outline"
        loading={dismiss.isPending}
        onClick={() =>
          dismiss.mutate(undefined, {
            onSuccess: () => {
              toast(t.dismissed)
              navigate(localize("/"))
            },
          })
        }
      >
        {t.notNow}
      </Button>
    )
  }
  return (
    <Button
      variant="outline"
      loading={reopen.isPending}
      onClick={() =>
        reopen.mutate(undefined, {
          onSuccess: () => toast.success(t.shownAgain),
        })
      }
    >
      {t.showAgain}
    </Button>
  )
}

/** Tools & Settings › Server setup: the first-run wizard, reachable any time. */
export function SetupPage() {
  const t = useMessages(setupMessages)
  const query = useSetup()
  const { view, isReady } = usePanelView()
  const { formatDate } = useFormatters()
  const status = query.data
  const note = status?.completed_at
    ? t.finishedOn(formatDate(status.completed_at))
    : status?.dismissed
      ? t.postponedNote
      : null

  return (
    <Page
      title={t.title}
      description={note ? `${t.description} ${note}` : t.description}
      actions={status ? <HeaderAction status={status} /> : null}
    >
      <QueryBoundary query={query} skeleton="detail">
        {(data) =>
          // The wizard keeps the step it opens on, so it waits for the view.
          isReady ? (
            <SetupWizard status={view === "own" ? forOwnView(data) : data} />
          ) : (
            <LoadingSkeleton kind="detail" />
          )
        }
      </QueryBoundary>
    </Page>
  )
}
