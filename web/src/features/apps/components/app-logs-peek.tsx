import { RefreshCwIcon, ScrollTextIcon } from "lucide-react"

import { DetailPeek } from "@/components/shared/detail-peek"
import { EmptyState } from "@/components/shared/empty-state"
import { QueryBoundary } from "@/components/shared/query-boundary"
import { Button } from "@/components/ui/button"
import { Spinner } from "@/components/ui/spinner"
import { useMessages } from "@/i18n"
import { siteName } from "@/lib/project-name"

import { useAppLogs } from "../hooks/use-apps"
import { appsMessages } from "../messages"
import type { App } from "../types"

type AppLogsPeekProps = {
  app: App
  /** One of the app's extra processes instead of the app itself. */
  process?: string
  open: boolean
  onOpenChange: (open: boolean) => void
}

/** Tail of the app's (or one process's) journal with a refresh button. */
export function AppLogsPeek({
  app,
  process,
  open,
  onOpenChange,
}: AppLogsPeekProps) {
  const t = useMessages(appsMessages)
  const l = t.logs
  const query = useAppLogs(app.domain_id, open, process)

  return (
    <DetailPeek
      open={open}
      onOpenChange={onOpenChange}
      icon={ScrollTextIcon}
      title={
        process
          ? l.processTitle(process, siteName(app.domain))
          : l.title(siteName(app.domain))
      }
      description={process ? l.processDescription : l.description}
      actions={
        <Button
          variant="outline"
          size="sm"
          disabled={query.isFetching}
          onClick={() => void query.refetch()}
        >
          {query.isFetching ? <Spinner /> : <RefreshCwIcon />}
          {l.refresh}
        </Button>
      }
    >
      <QueryBoundary query={query}>
        {(logs) =>
          logs.lines.length === 0 ? (
            <EmptyState
              icon={<ScrollTextIcon />}
              title={l.empty}
              description={l.emptyHint}
            />
          ) : (
            <pre className="min-h-0 flex-1 overflow-auto rounded-xl border border-gray-alpha-200 bg-muted p-4 font-mono text-xs whitespace-pre-wrap">
              {logs.lines.join("\n")}
            </pre>
          )
        }
      </QueryBoundary>
    </DetailPeek>
  )
}
