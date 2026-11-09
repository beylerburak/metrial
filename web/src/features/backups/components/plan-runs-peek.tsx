import { ArrowLeftIcon, HistoryIcon, RefreshCwIcon } from "lucide-react"
import { useState } from "react"

import {
  DataView,
  DateCell,
  MutedCell,
  type DataViewColumn,
} from "@/components/shared/data-view"
import { DetailPeek } from "@/components/shared/detail-peek"
import { Button } from "@/components/ui/button"
import { Spinner } from "@/components/ui/spinner"
import { useMessages } from "@/i18n"
import { useFormatters } from "@/lib/use-formatters"

import { usePlanRuns } from "../hooks/use-plans"
import { useFormatSize } from "../lib/use-format-size"
import { planMessages } from "../plan-messages"
import type { Plan, Run } from "../plan-types"
import { PlanRunBadge } from "./plan-run-badge"
import { PlanRunItems } from "./plan-run-items"

/** Run history of one plan; a run opens its items (polls while a run is in progress). */
export function PlanRunsPeek({
  plan,
  onClose,
}: {
  plan: Plan | null
  onClose: () => void
}) {
  const t = useMessages(planMessages)
  const r = t.runs
  const { formatDateTime } = useFormatters()
  const formatSize = useFormatSize()
  const [run, setRun] = useState<Run | null>(null)
  const query = usePlanRuns(plan?.id ?? null)

  const columns: DataViewColumn<Run>[] = [
    {
      id: "started",
      header: r.started,
      width: "minmax(8rem,1.5fr)",
      hideable: false,
      cell: (x) => <DateCell value={x.started_at} relative />,
    },
    {
      id: "status",
      header: r.status,
      width: "max-content",
      cell: (x) => <PlanRunBadge status={x.status} />,
    },
    {
      id: "trigger",
      header: r.trigger,
      width: "max-content",
      hideBelow: "sm",
      cell: (x) => <MutedCell>{t.trigger[x.trigger] ?? x.trigger}</MutedCell>,
    },
    {
      id: "items",
      header: r.items,
      width: "max-content",
      cell: (x) => (
        <MutedCell mono>{r.itemsLine(x.items_total, x.items_failed)}</MutedCell>
      ),
    },
    {
      id: "uploaded",
      header: r.uploaded,
      width: "max-content",
      align: "right",
      cell: (x) => <MutedCell mono>{formatSize(x.uploaded_bytes)}</MutedCell>,
    },
  ]

  const close = () => {
    setRun(null)
    onClose()
  }

  return (
    <DetailPeek
      open={!!plan}
      onOpenChange={(open) => !open && close()}
      icon={HistoryIcon}
      title={run ? r.runTitle(formatDateTime(run.started_at)) : r.title}
      description={plan?.name ?? ""}
      actions={
        run ? (
          <Button variant="outline" size="sm" onClick={() => setRun(null)}>
            <ArrowLeftIcon />
            {r.back}
          </Button>
        ) : (
          <Button
            variant="outline"
            size="sm"
            disabled={query.isFetching}
            onClick={() => void query.refetch()}
          >
            {query.isFetching ? <Spinner /> : <RefreshCwIcon />}
            {r.refresh}
          </Button>
        )
      }
    >
      {run ? (
        <PlanRunItems runId={run.id} />
      ) : (
        <DataView
          id="backup-plan-runs"
          urlPrefix="runs"
          query={query}
          columns={columns}
          toolbar={false}
          pageSize={0}
          getRowId={(x) => x.id}
          rowLabel={(x) => formatDateTime(x.started_at)}
          onRowClick={setRun}
          empty={{
            icon: <HistoryIcon />,
            title: r.empty,
            description: r.emptyHint,
          }}
        />
      )}
    </DetailPeek>
  )
}
