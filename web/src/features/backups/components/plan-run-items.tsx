import { HistoryIcon, KeyRoundIcon, TriangleAlertIcon } from "lucide-react"
import { useState } from "react"

import { Callout } from "@/components/shared/callout"
import { ConfirmDialog } from "@/components/shared/confirm-dialog"
import {
  DataView,
  MutedCell,
  PrimaryCell,
  type DataViewColumn,
} from "@/components/shared/data-view"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { useRecoveryKey } from "../hooks/use-backups"
import { usePlanRun } from "../hooks/use-plans"
import { useFormatSize } from "../lib/use-format-size"
import { backupsMessages } from "../messages"
import { planMessages } from "../plan-messages"
import type { RunItem } from "../plan-types"
import type { RecoveryKey } from "../types"
import { PlanRunBadge } from "./plan-run-badge"
import { RecoveryKeyDialog } from "./recovery-key-dialog"

/** The items of one plan run (panel and subscriptions); the panel item offers its recovery key. */
export function PlanRunItems({ runId }: { runId: number }) {
  const t = useMessages(planMessages)
  const r = t.runs
  const k = useMessages(backupsMessages).recoveryKey
  const errorMessage = useErrorMessage()
  const formatSize = useFormatSize()
  const query = usePlanRun(runId)
  const recovery = useRecoveryKey()
  const [keyFor, setKeyFor] = useState<number | null>(null)
  const [recoveryKey, setRecoveryKey] = useState<RecoveryKey | null>(null)
  const panel = query.data?.items.find(
    (i) =>
      i.kind === "panel" && i.backup_id !== null && i.status === "succeeded"
  )

  const columns: DataViewColumn<RunItem>[] = [
    {
      id: "label",
      header: r.item,
      width: "minmax(10rem,2fr)",
      hideable: false,
      cell: (i) => (
        <span title={i.error ?? i.warning ?? undefined} className="min-w-0">
          <PrimaryCell
            title={i.kind === "panel" ? t.scope.panel : i.label}
            subtitle={i.error ?? i.warning ?? undefined}
          />
        </span>
      ),
    },
    {
      id: "status",
      header: r.status,
      width: "max-content",
      cell: (i) =>
        i.status === "succeeded" && i.warning ? (
          <Badge variant="warning" size="sm">
            {r.warning}
          </Badge>
        ) : (
          <PlanRunBadge status={i.status} item />
        ),
    },
    {
      id: "backup",
      header: r.backup,
      width: "max-content",
      hideBelow: "sm",
      cell: (i) => (
        <MutedCell mono>
          {i.backup_id === null ? "—" : `#${i.backup_id}`}
        </MutedCell>
      ),
    },
    {
      id: "size",
      header: r.size,
      width: "max-content",
      align: "right",
      hideBelow: "sm",
      cell: (i) => <MutedCell mono>{formatSize(i.size_bytes)}</MutedCell>,
    },
    {
      id: "uploaded",
      header: r.uploaded,
      width: "max-content",
      align: "right",
      cell: (i) => <MutedCell mono>{formatSize(i.uploaded_bytes)}</MutedCell>,
    },
  ]

  return (
    <>
      {query.data?.error ? (
        <Callout icon={TriangleAlertIcon} variant="warning" lead={r.error}>
          {query.data.error}
        </Callout>
      ) : null}
      <DataView
        id="backup-plan-run-items"
        urlPrefix="items"
        query={{
          isPending: query.isPending,
          isError: query.isError,
          error: query.error,
          isFetching: query.isFetching,
          refetch: query.refetch,
          data: query.data?.items,
        }}
        columns={columns}
        toolbar={false}
        pageSize={0}
        getRowId={(i) => i.id}
        rowLabel={(i) => i.label}
        empty={{ icon: <HistoryIcon />, title: r.noItems }}
        rowActions={(i) =>
          i.kind === "panel" &&
          i.backup_id !== null &&
          i.status === "succeeded" ? (
            <Button
              variant="outline"
              size="sm"
              onClick={() => {
                recovery.reset()
                setKeyFor(i.backup_id)
              }}
            >
              <KeyRoundIcon />
              {r.recoveryKey}
            </Button>
          ) : null
        }
      />
      {panel ? (
        <Callout icon={KeyRoundIcon} variant="caution" lead={r.recoveryKey}>
          {r.panelKeyWarning}
        </Callout>
      ) : null}
      <ConfirmDialog
        open={keyFor !== null}
        onOpenChange={(open) => !open && setKeyFor(null)}
        title={k.confirmTitle}
        description={k.panelConfirmDescription}
        submitLabel={k.confirmSubmit}
        isPending={recovery.isPending}
        error={recovery.error ? errorMessage(recovery.error) : null}
        onConfirm={() =>
          keyFor !== null &&
          recovery.mutate(keyFor, {
            onSuccess: (key) => {
              setKeyFor(null)
              setRecoveryKey(key)
            },
          })
        }
      />
      <RecoveryKeyDialog
        recoveryKey={recoveryKey}
        onClose={() => setRecoveryKey(null)}
        panel
      />
    </>
  )
}
