import { ArchiveIcon, DatabaseBackupIcon, FlaskConicalIcon } from "lucide-react"
import { useNavigate } from "react-router"
import { toast } from "sonner"

import {
  DataView,
  DateCell,
  MutedCell,
  PrimaryCell,
  type DataViewColumn,
  type DataViewFilter,
} from "@/components/shared/data-view"
import { RowActionsMenu } from "@/components/shared/row-actions-menu"
import { SectionCard } from "@/components/shared/section-card"
import { useRecordPath } from "@/features/subscriptions"
import { useLocalizedPath, useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { drillMessages } from "../drill-messages"
import type { DrillOverview } from "../drill-types"
import { useDrillOverview, useStartDrillOf } from "../hooks/use-drills"
import { DrillBadge } from "./drill-badge"

/**
 * Restore tests of every subscription with a backup (Tools & Settings › Backups, admin and
 * staff): which sites' backups are proven restorable, failed ones first.
 */
export function DrillOverviewSection() {
  const t = useMessages(drillMessages)
  const o = t.overview
  const errorMessage = useErrorMessage()
  const navigate = useNavigate()
  const localize = useLocalizedPath()
  const recordPath = useRecordPath()
  const query = useDrillOverview()
  const start = useStartDrillOf()

  const test = (row: DrillOverview) =>
    start.mutate(row.subscription_id, {
      onSuccess: () => toast.success(t.started),
      onError: (error) => toast.error(errorMessage(error)),
    })

  const columns: DataViewColumn<DrillOverview>[] = [
    {
      id: "subscription",
      header: o.columns.subscription,
      width: "minmax(12rem,2fr)",
      hideable: false,
      sortValue: (r) => r.domain,
      cell: (r) => (
        <PrimaryCell
          icon={DatabaseBackupIcon}
          title={r.domain}
          subtitle={
            r.plans.length > 0
              ? r.plans.map((p) => p.name).join(", ")
              : r.own_schedule
                ? o.ownSchedule
                : o.noSchedule
          }
        />
      ),
    },
    {
      id: "lastTest",
      header: o.columns.lastTest,
      width: "max-content",
      sortValue: (r) => r.state,
      cell: (r) => (
        <DrillBadge
          status={
            r.running
              ? "running"
              : r.state === "untested" && r.last_status === "ok"
                ? "stale"
                : r.state
          }
        />
      ),
    },
    {
      id: "tested",
      header: o.columns.tested,
      width: "max-content",
      hideBelow: "sm",
      sortValue: (r) => r.last_finished_at,
      cell: (r) => (
        <DateCell value={r.last_finished_at} relative empty={o.never} />
      ),
    },
    {
      id: "checked",
      header: o.columns.checked,
      width: "minmax(10rem,2fr)",
      hideBelow: "md",
      cell: (r) => <Checked row={r} />,
    },
  ]

  const filters: DataViewFilter<DrillOverview>[] = [
    {
      id: "state",
      label: o.filter.label,
      pinned: true,
      options: (["failed", "untested", "ok"] as const).map((value) => ({
        value,
        label: o.filter[value],
      })),
      value: (r) => r.state,
    },
  ]

  return (
    <SectionCard as="div" bare title={o.title} description={t.description}>
      <DataView
        id="backup-drills"
        urlPrefix="drill"
        query={query}
        columns={columns}
        filters={filters}
        pageSize={0}
        getRowId={(r) => r.subscription_id}
        rowLabel={(r) => r.domain}
        rowHref={(r) =>
          localize(`${recordPath(r.subscription_id)}?tab=backups`)
        }
        search={(r) => r.domain}
        searchPlaceholder={o.search}
        empty={{
          icon: <ArchiveIcon />,
          title: o.empty.title,
          description: o.empty.description,
        }}
        rowActions={(r) => (
          <RowActionsMenu
            label={o.actionsFor(r.domain)}
            actions={[
              {
                label: o.testNow,
                icon: FlaskConicalIcon,
                disabled:
                  r.running ||
                  (start.isPending && start.variables === r.subscription_id),
                onSelect: () => test(r),
              },
              {
                label: o.openBackups,
                icon: ArchiveIcon,
                onSelect: () =>
                  void navigate(
                    localize(`${recordPath(r.subscription_id)}?tab=backups`)
                  ),
              },
            ]}
          />
        )}
      />
    </SectionCard>
  )
}

/** What the last passed test counted, or why the failed one failed. */
function Checked({ row }: { row: DrillOverview }) {
  const t = useMessages(drillMessages)
  if (row.last_status === "failed") {
    return (
      <span
        className="block truncate text-error"
        title={row.error ?? undefined}
      >
        {row.error?.split("\n")[0] ?? t.status.failed}
      </span>
    )
  }
  if (row.last_status === "ok" && row.checked) {
    return <MutedCell>{t.summary(row.checked) || t.nothingCounted}</MutedCell>
  }
  return <MutedCell>—</MutedCell>
}
