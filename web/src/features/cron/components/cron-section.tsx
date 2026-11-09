import {
  HistoryIcon,
  PauseIcon,
  PencilIcon,
  PlayIcon,
  PlusIcon,
  TimerIcon,
  Trash2Icon,
  ZapIcon,
} from "lucide-react"
import type { UseQueryResult } from "@tanstack/react-query"
import { useState, type ReactNode } from "react"

import { ConfirmDialog } from "@/components/shared/confirm-dialog"
import { Callout } from "@/components/shared/callout"
import {
  DataView,
  DateCell,
  MutedCell,
  PrimaryCell,
  RowQuickAction,
  type DataViewColumn,
  type DataViewFilter,
} from "@/components/shared/data-view"
import { RowActionsMenu } from "@/components/shared/row-actions-menu"
import { SectionHeader } from "@/components/shared/section-card"
import { Button } from "@/components/ui/button"
import { Switch } from "@/components/ui/switch"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { useCronJobs, useCronMutations } from "../hooks/use-cron"
import { describeSchedule } from "../lib/schedule"
import { cronMessages } from "../messages"
import type { CronJob } from "../types"
import { CronJobPeek } from "./cron-job-peek"
import { CronRunsPeek } from "./cron-runs-peek"
import { RunResultBadge } from "./run-result-badge"

type CronSectionProps = {
  subscriptionId: number
  suspended: boolean
}

type Panel =
  | { kind: "edit"; job: CronJob | null }
  | { kind: "runs" | "remove"; job: CronJob }

/** Cron tab of the subscription page: jobs, create/edit peek, run history, delete. */
export function CronSection({ subscriptionId, suspended }: CronSectionProps) {
  const t = useMessages(cronMessages)
  const query = useCronJobs(subscriptionId)
  const [panel, setPanel] = useState<Panel | null>(null)
  // Bumped on every open so the form starts from the job's current values.
  const [generation, setGeneration] = useState(0)
  const open = (next: Panel) => {
    setGeneration((g) => g + 1)
    setPanel(next)
  }
  const close = () => setPanel(null)

  const addButton = (size: "sm" | "default") => (
    <Button size={size} onClick={() => open({ kind: "edit", job: null })}>
      <PlusIcon strokeWidth={1.5} />
      {t.add}
    </Button>
  )

  return (
    <>
      <section className="flex min-w-0 flex-col gap-3">
        <SectionHeader
          title={t.title}
          description={t.description}
          actions={(query.data?.length ?? 0) > 0 ? addButton("sm") : null}
        />
        {suspended ? (
          <Callout icon={TimerIcon} variant="caution" lead={t.suspended} />
        ) : null}
        <CronTable
          query={query}
          subscriptionId={subscriptionId}
          suspended={suspended}
          onOpen={open}
          emptyAction={addButton("default")}
        />
      </section>
      <CronJobPeek
        key={`edit-${generation}`}
        subscriptionId={subscriptionId}
        job={panel?.kind === "edit" ? panel.job : null}
        open={panel?.kind === "edit"}
        onOpenChange={(next) => (next ? null : close())}
      />
      {panel && panel.kind !== "edit" ? (
        <>
          <CronRunsPeek
            job={panel.job}
            open={panel.kind === "runs"}
            onOpenChange={(next) => (next ? null : close())}
          />
          <RemoveCronDialog
            subscriptionId={subscriptionId}
            job={panel.job}
            open={panel.kind === "remove"}
            onClose={close}
          />
        </>
      ) : null}
    </>
  )
}

function CronTable({
  query,
  subscriptionId,
  suspended,
  onOpen,
  emptyAction,
}: {
  query: UseQueryResult<CronJob[]>
  subscriptionId: number
  suspended: boolean
  onOpen: (panel: Panel) => void
  emptyAction: ReactNode
}) {
  const t = useMessages(cronMessages)
  const c = t.columns
  const m = useCronMutations(subscriptionId)

  const columns: DataViewColumn<CronJob>[] = [
    {
      id: "command",
      header: c.command,
      width: "minmax(12rem,2fr)",
      hideable: false,
      cell: (job) => {
        const described = describeSchedule(job.schedule)
        return (
          <PrimaryCell
            icon={TimerIcon}
            title={<span className="font-mono text-[13px]">{job.command}</span>}
            subtitle={described ? t.describe(described) : job.schedule}
          />
        )
      },
      sortValue: (job) => job.command,
    },
    {
      id: "schedule",
      header: c.schedule,
      width: "max-content",
      hideBelow: "md",
      cell: (job) => <MutedCell code>{job.schedule}</MutedCell>,
      sortValue: (job) => job.schedule,
    },
    {
      id: "lastRun",
      header: c.lastRun,
      width: "max-content",
      hideBelow: "sm",
      cell: (job) =>
        job.last_run ? (
          <button
            type="button"
            className="flex items-center gap-2 rounded-xs text-sm focus-ring"
            onClick={() => onOpen({ kind: "runs", job })}
          >
            <RunResultBadge run={job.last_run} />
            <DateCell value={job.last_run.started_at} relative />
          </button>
        ) : (
          <MutedCell>{t.never}</MutedCell>
        ),
      sortValue: (job) => job.last_run?.started_at,
    },
    {
      id: "enabled",
      header: c.enabled,
      width: "max-content",
      cell: (job) => (
        <Switch
          checked={job.enabled}
          disabled={m.toggle.isPending}
          aria-label={`${c.enabled}: ${job.command}`}
          onCheckedChange={(enabled) =>
            m.toggle.mutate({ id: job.id, enabled })
          }
        />
      ),
      sortValue: (job) => job.enabled,
    },
  ]

  const filters: DataViewFilter<CronJob>[] = [
    {
      id: "enabled",
      label: c.enabled,
      pinned: true,
      options: [
        { value: "on", label: t.filter.on },
        { value: "off", label: t.filter.off },
      ],
      value: (job) => (job.enabled ? "on" : "off"),
    },
    {
      id: "result",
      label: t.filter.result,
      pinned: true,
      options: [
        { value: "success", label: t.results.success },
        { value: "failed", label: t.filter.failed },
        { value: "running", label: t.results.running },
        { value: "never", label: t.never },
      ],
      value: (job) =>
        !job.last_run
          ? "never"
          : job.last_run.result === "success" ||
              job.last_run.result === "running"
            ? job.last_run.result
            : "failed",
    },
    {
      id: "lastRun",
      kind: "date",
      label: c.lastRun,
      value: (job) => job.last_run?.started_at,
    },
  ]

  return (
    <DataView
      id="cron-jobs"
      urlPrefix="cr"
      query={query}
      columns={columns}
      filters={filters}
      getRowId={(job) => job.id}
      rowLabel={(job) => job.command}
      onRowClick={(job) => onOpen({ kind: "edit", job })}
      search={(job) => `${job.command} ${job.schedule}`}
      searchPlaceholder={t.search}
      defaultSort={{ id: "command", desc: false }}
      pageSize={0}
      empty={{
        icon: <TimerIcon />,
        title: t.empty.title,
        description: t.empty.description,
        action: emptyAction,
      }}
      rowActions={(job) => (
        <>
          <RowQuickAction
            label={t.actions.run}
            icon={ZapIcon}
            disabled={suspended || m.run.isPending}
            onClick={() => m.run.mutate(job.id)}
          />
          <RowActionsMenu
            label={`${t.actions.more}: ${job.command}`}
            actions={[
              {
                label: t.actions.run,
                icon: ZapIcon,
                disabled: suspended || m.run.isPending,
                onSelect: () => m.run.mutate(job.id),
              },
              {
                label: t.actions.edit,
                icon: PencilIcon,
                onSelect: () => onOpen({ kind: "edit", job }),
              },
              {
                label: t.actions.runs,
                icon: HistoryIcon,
                onSelect: () => onOpen({ kind: "runs", job }),
              },
              {
                label: job.enabled ? t.actions.disable : t.actions.enable,
                icon: job.enabled ? PauseIcon : PlayIcon,
                onSelect: () =>
                  m.toggle.mutate({ id: job.id, enabled: !job.enabled }),
              },
              {
                label: t.actions.remove,
                icon: Trash2Icon,
                destructive: true,
                onSelect: () => onOpen({ kind: "remove", job }),
              },
            ]}
          />
        </>
      )}
    />
  )
}

function RemoveCronDialog({
  subscriptionId,
  job,
  open,
  onClose,
}: {
  subscriptionId: number
  job: CronJob
  open: boolean
  onClose: () => void
}) {
  const t = useMessages(cronMessages)
  const r = t.removeDialog
  const { remove } = useCronMutations(subscriptionId)
  const errorMessage = useErrorMessage()

  return (
    <ConfirmDialog
      open={open}
      onOpenChange={(next) => {
        if (!next) {
          remove.reset()
          onClose()
        }
      }}
      title={r.title}
      description={r.description(job.command)}
      submitLabel={r.submit}
      destructive
      isPending={remove.isPending}
      error={remove.isError ? errorMessage(remove.error) : null}
      onConfirm={() => remove.mutate(job.id, { onSuccess: onClose })}
    />
  )
}
