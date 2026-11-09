import { HistoryIcon, RefreshCwIcon } from "lucide-react"

import { DetailPeek } from "@/components/shared/detail-peek"
import { EmptyState } from "@/components/shared/empty-state"
import { QueryBoundary } from "@/components/shared/query-boundary"
import { Button } from "@/components/ui/button"
import { Spinner } from "@/components/ui/spinner"
import { useMessages } from "@/i18n"
import { useFormatters } from "@/lib/use-formatters"

import { useCronRuns } from "../hooks/use-cron"
import { cronMessages } from "../messages"
import type { CronJob } from "../types"
import { RunResultBadge } from "./run-result-badge"

type CronRunsPeekProps = {
  job: CronJob
  open: boolean
  onOpenChange: (open: boolean) => void
}

function seconds(ms: number): string {
  return ms < 1000 ? `${ms} ms` : `${(ms / 1000).toFixed(1)} s`
}

/** The latest runs of one job: when, outcome, duration and the output tail. */
export function CronRunsPeek({ job, open, onOpenChange }: CronRunsPeekProps) {
  const t = useMessages(cronMessages)
  const p = t.runsPeek
  const query = useCronRuns(job.id, open)
  const { formatDateTime } = useFormatters()

  return (
    <DetailPeek
      open={open}
      onOpenChange={onOpenChange}
      icon={HistoryIcon}
      title={p.title}
      description={job.command}
      actions={
        <Button
          variant="outline"
          size="sm"
          disabled={query.isFetching}
          onClick={() => void query.refetch()}
        >
          {query.isFetching ? <Spinner /> : <RefreshCwIcon />}
          {p.refresh}
        </Button>
      }
    >
      <QueryBoundary query={query}>
        {(runs) =>
          runs.length === 0 ? (
            <EmptyState
              icon={HistoryIcon}
              title={p.empty}
              description={p.emptyHint}
            />
          ) : (
            <ul className="flex flex-col gap-3">
              {runs.map((run) => (
                <li
                  key={run.started_at}
                  className="rounded-xl border bg-background p-4"
                >
                  <div className="flex flex-wrap items-center justify-between gap-2 text-sm">
                    <span className="font-medium">
                      {formatDateTime(run.started_at)}
                    </span>
                    <span className="flex items-center gap-2 text-secondary">
                      {run.duration_ms !== null
                        ? `${p.duration}: ${seconds(run.duration_ms)}`
                        : null}
                      <RunResultBadge run={run} />
                    </span>
                  </div>
                  <pre className="mt-3 max-h-60 overflow-auto rounded-[10px] bg-gray-alpha-50 p-3 font-mono text-xs whitespace-pre-wrap text-secondary">
                    {run.output || p.noOutput}
                  </pre>
                </li>
              ))}
            </ul>
          )
        }
      </QueryBoundary>
    </DetailPeek>
  )
}
