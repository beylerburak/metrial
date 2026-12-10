import { toast } from "sonner"

import { InfoRow } from "@/components/shared/info-section"
import { SectionCard } from "@/components/shared/section-card"
import { Button } from "@/components/ui/button"
import { useIsOperator } from "@/features/auth"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"
import { useFormatters } from "@/lib/use-formatters"

import { drillMessages } from "../drill-messages"
import type { Drill } from "../drill-types"
import { useDrills, useStartDrill } from "../hooks/use-drills"
import type { Backup } from "../types"
import { DrillBadge } from "./drill-badge"

/**
 * "Last restore test: passed, <date>" of one subscription's backups, what the test checked,
 * and (admin and staff) the action that starts one. Customers see the results only.
 */
export function RestoreTestSection({
  subscriptionId,
  backups,
}: {
  subscriptionId: number
  backups: Backup[]
}) {
  const t = useMessages(drillMessages)
  const errorMessage = useErrorMessage()
  const { formatDateTime } = useFormatters()
  const isOperator = useIsOperator()
  const drills = useDrills(subscriptionId)
  const start = useStartDrill(subscriptionId)

  // The first result is the newest, whatever its state.
  const running = drills.data?.find((d) => d.status === "running")
  const last = drills.data?.find((d) => d.status !== "running")
  const backup = backups.find((b) => b.id === last?.backup_id)
  const canTest = backups.some((b) => b.status === "succeeded")

  const test = () =>
    start.mutate(undefined, {
      onSuccess: () => toast.success(t.started),
      onError: (error) => toast.error(errorMessage(error)),
    })

  return (
    <SectionCard
      title={t.title}
      description={t.description}
      actions={
        isOperator ? (
          <Button
            variant="outline"
            loading={start.isPending}
            disabled={!canTest || !!running}
            title={canTest ? undefined : t.noBackup}
            onClick={test}
          >
            {t.test}
          </Button>
        ) : null
      }
    >
      <InfoRow label={t.rows.last}>
        <span className="flex flex-wrap items-center gap-x-2 gap-y-1">
          <DrillBadge
            status={running ? "running" : (last?.status ?? "untested")}
          />
          <span className="text-secondary">
            {running
              ? t.runningSince(formatDateTime(running.started_at))
              : last?.finished_at
                ? formatDateTime(last.finished_at)
                : t.never}
          </span>
        </span>
      </InfoRow>
      {last ? (
        <>
          <InfoRow label={last.status === "ok" ? t.rows.checked : t.rows.error}>
            <Result drill={last} />
          </InfoRow>
          <InfoRow label={t.rows.backup}>
            {last.backup_id === null || !backup
              ? t.backupRemoved
              : t.backupOf(
                  formatDateTime(backup.created_at),
                  backup.destination_name ?? last.checked.destination ?? null
                )}
          </InfoRow>
        </>
      ) : null}
    </SectionCard>
  )
}

/** What a passed test counted, or why a failed one failed. */
function Result({ drill }: { drill: Drill }) {
  const t = useMessages(drillMessages)
  if (drill.status === "failed") {
    return (
      <span className="whitespace-pre-line text-error">
        {drill.error ?? t.status.failed}
      </span>
    )
  }
  return <>{t.summary(drill.checked) || t.nothingCounted}</>
}
