import { RefreshCwIcon, ScrollTextIcon } from "lucide-react"
import { useState } from "react"

import { EmptyState } from "@/components/shared/empty-state"
import { QueryBoundary } from "@/components/shared/query-boundary"
import { Button } from "@/components/ui/button"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"
import { Spinner } from "@/components/ui/spinner"
import { useMessages } from "@/i18n"

import { useStackLogs } from "../hooks/use-stacks"
import { stacksMessages } from "../messages"
import type { Stack } from "../types"

const ALL = "__all__"
const LINES = [100, 200, 500, 1000]

/** Tail of the stack's logs: all services or one, with a refresh button. */
export function StackLogs({
  stack,
  active,
}: {
  stack: Stack
  active: boolean
}) {
  const t = useMessages(stacksMessages)
  const l = t.logs
  const [service, setService] = useState(ALL)
  const [lines, setLines] = useState(200)
  const query = useStackLogs(
    stack.id,
    service === ALL ? "" : service,
    lines,
    active
  )

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3">
      <div className="flex flex-wrap items-center gap-2">
        <Select value={service} onValueChange={setService}>
          <SelectTrigger size="sm" className="w-44" aria-label={l.service}>
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value={ALL}>{l.allServices}</SelectItem>
            {stack.services.map((s) => (
              <SelectItem key={s.name} value={s.name}>
                {s.name}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
        <Select
          value={String(lines)}
          onValueChange={(v) => setLines(Number(v))}
        >
          <SelectTrigger size="sm" className="w-36" aria-label={l.lines}>
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {LINES.map((n) => (
              <SelectItem key={n} value={String(n)}>
                {l.linesOption(n)}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
        <Button
          variant="outline"
          size="sm"
          className="ml-auto"
          disabled={query.isFetching}
          onClick={() => void query.refetch()}
        >
          {query.isFetching ? <Spinner /> : <RefreshCwIcon />}
          {l.refresh}
        </Button>
      </div>
      <QueryBoundary query={query}>
        {(logs) =>
          logs.lines.length === 0 ? (
            <EmptyState
              icon={<ScrollTextIcon />}
              title={l.empty}
              description={l.emptyHint}
            />
          ) : (
            <pre className="max-h-[32rem] min-h-40 flex-1 overflow-auto rounded-xl border border-gray-alpha-200 bg-muted p-4 font-mono text-xs whitespace-pre-wrap">
              {logs.lines.join("\n")}
            </pre>
          )
        }
      </QueryBoundary>
    </div>
  )
}
