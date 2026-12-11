import {
  CalendarClockIcon,
  HistoryIcon,
  PencilIcon,
  PlayIcon,
  PlusIcon,
  Trash2Icon,
} from "lucide-react"
import { useState } from "react"
import { toast } from "sonner"

import { ConfirmDialog } from "@/components/shared/confirm-dialog"
import {
  DataView,
  DateCell,
  MutedCell,
  PrimaryCell,
  RowQuickAction,
  type DataViewColumn,
} from "@/components/shared/data-view"
import { RowActionsMenu } from "@/components/shared/row-actions-menu"
import { SectionCard } from "@/components/shared/section-card"
import { Button } from "@/components/ui/button"
import { Switch } from "@/components/ui/switch"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { drillMessages } from "../drill-messages"
import { useDrillOverview } from "../hooks/use-drills"
import {
  usePlans,
  useRemovePlan,
  useRunPlan,
  useSetPlanEnabled,
} from "../hooks/use-plans"
import { usePlanDescribe } from "../lib/plan-describe"
import { backupsMessages } from "../messages"
import { planMessages } from "../plan-messages"
import type { Plan } from "../plan-types"
import { PlanDrillBadge } from "./plan-drill-badge"
import { PlanPeek } from "./plan-peek"
import { PlanRunBadge } from "./plan-run-badge"
import { PlanRunsPeek } from "./plan-runs-peek"

/** Server backup plans (admin): list, create/edit peek, run now, history, delete. */
export function PlansSection() {
  const t = useMessages(planMessages)
  const local = useMessages(backupsMessages).localStorage
  const errorMessage = useErrorMessage()
  const describe = usePlanDescribe()
  const query = usePlans()
  const drillT = useMessages(drillMessages)
  const drills = useDrillOverview()
  const toggle = useSetPlanEnabled()
  const run = useRunPlan()
  const remove = useRemovePlan()
  const [peek, setPeek] = useState<{ plan: Plan | null } | null>(null)
  const [historyOf, setHistoryOf] = useState<Plan | null>(null)
  const [removing, setRemoving] = useState<Plan | null>(null)

  const runNow = (plan: Plan) =>
    run.mutate(plan.id, {
      onSuccess: () =>
        toast.success(t.runStartedToast(plan.name), {
          description: t.runStartedHint,
          action: { label: t.history, onClick: () => setHistoryOf(plan) },
        }),
      onError: (e) => toast.error(errorMessage(e)),
    })

  const columns: DataViewColumn<Plan>[] = [
    {
      id: "name",
      header: t.columns.name,
      width: "minmax(12rem,2fr)",
      hideable: false,
      sortValue: (p) => p.name,
      cell: (p) => (
        <PrimaryCell
          icon={CalendarClockIcon}
          title={p.name}
          subtitle={describe.scope(p)}
        />
      ),
    },
    {
      id: "schedule",
      header: t.columns.schedule,
      width: "minmax(10rem,1.5fr)",
      hideBelow: "md",
      cell: (p) => <MutedCell>{describe.schedule(p)}</MutedCell>,
    },
    {
      id: "destination",
      header: t.columns.destination,
      width: "max-content",
      hideBelow: "lg",
      sortValue: (p) => p.destination_name,
      cell: (p) => (
        <MutedCell>
          {p.destination_id === null ? local : p.destination_name}
        </MutedCell>
      ),
    },
    {
      id: "lastRun",
      header: t.columns.lastRun,
      width: "max-content",
      hideBelow: "sm",
      sortValue: (p) => p.last_run?.started_at,
      cell: (p) =>
        p.last_run ? (
          <button
            type="button"
            className="flex items-center gap-2 rounded-xs text-sm focus-ring"
            onClick={() => setHistoryOf(p)}
          >
            <PlanRunBadge status={p.last_run.status} />
            <DateCell value={p.last_run.started_at} relative />
          </button>
        ) : (
          <MutedCell>{t.never}</MutedCell>
        ),
    },
    {
      id: "restoreTests",
      header: drillT.overview.plans.column,
      width: "max-content",
      hideBelow: "lg",
      cell: (p) => (
        <PlanDrillBadge
          rows={drills.data?.filter((r) => r.plans.some((x) => x.id === p.id))}
        />
      ),
    },
    {
      id: "nextRun",
      header: t.columns.nextRun,
      width: "max-content",
      hideBelow: "lg",
      sortValue: (p) => p.next_run,
      cell: (p) => <DateCell value={p.enabled ? p.next_run : null} relative />,
    },
    {
      id: "enabled",
      header: t.columns.enabled,
      width: "max-content",
      sortValue: (p) => p.enabled,
      cell: (p) => (
        <Switch
          checked={p.enabled}
          disabled={toggle.isPending && toggle.variables?.id === p.id}
          aria-label={`${t.columns.enabled}: ${p.name}`}
          onCheckedChange={(enabled) =>
            toggle.mutate(
              { id: p.id, enabled },
              {
                onSuccess: (saved) =>
                  toast.success(
                    saved.enabled
                      ? t.enabledToast(saved.name)
                      : t.disabledToast(saved.name)
                  ),
                onError: (e) => toast.error(errorMessage(e)),
              }
            )
          }
        />
      ),
    },
  ]

  const addButton = (
    <Button onClick={() => setPeek({ plan: null })}>
      <PlusIcon />
      {t.section.add}
    </Button>
  )

  return (
    <SectionCard
      as="div"
      bare
      title={t.section.title}
      description={t.section.description}
      actions={addButton}
    >
      <DataView
        id="backup-plans"
        urlPrefix="plan"
        query={query}
        columns={columns}
        toolbar={false}
        pageSize={0}
        getRowId={(p) => p.id}
        rowLabel={(p) => p.name}
        onRowClick={(p) => setPeek({ plan: p })}
        empty={{
          icon: <CalendarClockIcon />,
          title: t.empty.title,
          description: t.empty.description,
          action: addButton,
        }}
        rowActions={(p) => (
          <>
            <RowQuickAction
              label={t.runNow}
              icon={PlayIcon}
              disabled={run.isPending || p.last_run?.status === "running"}
              onClick={() => runNow(p)}
            />
            <RowActionsMenu
              label={t.actionsFor(p.name)}
              actions={[
                {
                  label: t.runNow,
                  icon: PlayIcon,
                  disabled: run.isPending || p.last_run?.status === "running",
                  onSelect: () => runNow(p),
                },
                {
                  label: t.edit,
                  icon: PencilIcon,
                  onSelect: () => setPeek({ plan: p }),
                },
                {
                  label: t.history,
                  icon: HistoryIcon,
                  onSelect: () => setHistoryOf(p),
                },
                {
                  label: t.remove,
                  icon: Trash2Icon,
                  destructive: true,
                  onSelect: () => {
                    remove.reset()
                    setRemoving(p)
                  },
                },
              ]}
            />
          </>
        )}
      />
      <PlanPeek
        open={!!peek}
        onOpenChange={(open) => !open && setPeek(null)}
        plan={peek?.plan ?? null}
      />
      <PlanRunsPeek plan={historyOf} onClose={() => setHistoryOf(null)} />
      <ConfirmDialog
        open={!!removing}
        onOpenChange={(open) => !open && setRemoving(null)}
        title={t.removeDialog.title(removing?.name ?? "")}
        description={t.removeDialog.description}
        submitLabel={t.removeDialog.submit}
        destructive
        isPending={remove.isPending}
        error={remove.error ? errorMessage(remove.error) : null}
        onConfirm={() =>
          removing &&
          remove.mutate(removing.id, {
            onSuccess: () => {
              setRemoving(null)
              toast.success(t.removedToast)
            },
          })
        }
      />
    </SectionCard>
  )
}
