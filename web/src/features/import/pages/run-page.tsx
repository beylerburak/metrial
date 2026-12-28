import { ExternalLinkIcon, PlayIcon } from "lucide-react"
import { useState } from "react"
import { Link, useParams } from "react-router"

import { BackLink } from "@/components/shared/back-link"
import { ConfirmDialog } from "@/components/shared/confirm-dialog"
import { Page } from "@/components/shared/page"
import { QueryBoundary } from "@/components/shared/query-boundary"
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import { Spinner } from "@/components/ui/spinner"
import { useRecordPath } from "@/features/subscriptions"
import { useLocalizedPath, useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"
import { toast } from "sonner"

import { CutoverReport } from "../components/cutover-report"
import { RunStatusBadge } from "../components/run-status-badge"
import { StepList } from "../components/step-list"
import { useCancelRun, useResumeRun, useRun } from "../hooks/use-import"
import { isActive } from "../lib/format"
import { importMessages } from "../messages"

export function RunPage() {
  const { id } = useParams<{ id: string }>()
  const runId = Number(id) || 0
  const t = useMessages(importMessages)
  const localize = useLocalizedPath()
  const recordPath = useRecordPath()
  const errorMessage = useErrorMessage()
  const query = useRun(runId)
  const cancel = useCancelRun()
  const resume = useResumeRun()
  const [cancelling, setCancelling] = useState(false)
  const run = query.data

  return (
    <Page
      title={run ? t.run.title(run.source_key) : t.title}
      crumb={t.run.crumb(runId)}
      back={
        <BackLink to={localize("/settings/import?tab=runs")}>
          {t.run.back}
        </BackLink>
      }
      badges={run ? <RunStatusBadge status={run.status} /> : undefined}
      description={run ? t.run.meta(run.id, run.actor) : undefined}
      actions={
        run ? (
          <>
            {run.subscription_id ? (
              <Button variant="outline" asChild>
                <Link to={localize(recordPath(run.subscription_id))}>
                  <ExternalLinkIcon />
                  {t.run.subscription}
                </Link>
              </Button>
            ) : null}
            {isActive(run.status) ? (
              <Button
                variant="outline"

                disabled={run.cancel_requested}
                onClick={() => {
                  cancel.reset()
                  setCancelling(true)
                }}
              >
                {t.runs.cancel}
              </Button>
            ) : null}
            {run.status === "failed" || run.status === "cancelled" ? (
              <Button
                disabled={resume.isPending}
                onClick={() =>
                  resume.mutate(run.id, {
                    onError: (error) => toast.error(errorMessage(error)),
                  })
                }
              >
                {resume.isPending ? <Spinner /> : <PlayIcon />}
                {t.runs.resume}
              </Button>
            ) : null}
          </>
        ) : undefined
      }
    >
      <QueryBoundary query={query} skeleton="table">
        {(r) => (
          <>
            {r.cancel_requested && isActive(r.status) ? (
              <p className="text-sm text-secondary">{t.run.cancelRequested}</p>
            ) : null}
            {r.error ? (
              <Alert variant="destructive">
                <AlertTitle>{t.run.error}</AlertTitle>
                <AlertDescription>{r.error}</AlertDescription>
              </Alert>
            ) : null}
            <section className="flex flex-col gap-3">
              <header className="flex items-baseline justify-between gap-4">
                <h2 className="text-md font-medium text-foreground">
                  {t.run.steps}
                </h2>
                <span className="text-sm text-secondary tabular-nums">
                  {t.run.progress(r.steps_done, r.steps_total)}
                </span>
              </header>
              <StepList steps={r.steps} />
            </section>
            {r.report ? <CutoverReport report={r.report} /> : null}
          </>
        )}
      </QueryBoundary>
      <ConfirmDialog
        open={cancelling}
        onOpenChange={setCancelling}
        title={t.runs.cancelDialog.title}
        description={t.runs.cancelDialog.description}
        submitLabel={t.runs.cancelDialog.submit}
        destructive
        isPending={cancel.isPending}
        error={cancel.isError ? errorMessage(cancel.error) : null}
        onConfirm={() =>
          cancel.mutate(runId, { onSuccess: () => setCancelling(false) })
        }
      />
    </Page>
  )
}
