import {
  CogIcon,
  FlaskConicalIcon,
  PlayIcon,
  RefreshCwIcon,
  RotateCwIcon,
  SquareIcon,
  type LucideIcon,
} from "lucide-react"
import { useState } from "react"
import { toast } from "sonner"

import { ConfirmDialog } from "@/components/shared/confirm-dialog"
import {
  DataView,
  MutedCell,
  PrimaryCell,
  RowQuickAction,
  type DataViewColumn,
  type DataViewFilter,
} from "@/components/shared/data-view"
import { RowActionsMenu } from "@/components/shared/row-actions-menu"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { useServiceAction } from "../hooks/use-services"
import { formatUptime } from "../lib/format"
import { servicesMessages } from "../messages"
import type { ServiceVerb, ServiceView } from "../types"
import { ConfigTestDialog } from "./config-test-dialog"
import { ServiceState } from "./service-state"

const VERB_ICONS: Record<ServiceVerb, LucideIcon> = {
  start: PlayIcon,
  stop: SquareIcon,
  restart: RotateCwIcon,
  reload: RefreshCwIcon,
}

/** Verbs that interrupt the service ask first. */
const CONFIRMED: ServiceVerb[] = ["stop", "restart"]

type Pending = { service: ServiceView; verb: "stop" | "restart" }

export function ServicesTable({
  services,
  system,
}: {
  services: ServiceView[]
  system: boolean
}) {
  const t = useMessages(servicesMessages)
  const errorMessage = useErrorMessage()
  const action = useServiceAction()
  const [confirming, setConfirming] = useState<Pending | null>(null)
  const [testing, setTesting] = useState<string | null>(null)

  function run(service: ServiceView, verb: ServiceVerb) {
    action.mutate(
      { name: service.name, verb },
      {
        onSuccess: () => {
          toast.success(
            system
              ? t.done[verb](service.name)
              : t.simulated(t.done[verb](service.name))
          )
          setConfirming(null)
        },
        onError: (error) => {
          if (!CONFIRMED.includes(verb)) toast.error(errorMessage(error))
        },
      }
    )
  }

  function select(service: ServiceView, verb: ServiceVerb) {
    if (verb === "stop" || verb === "restart") {
      action.reset()
      setConfirming({ service, verb })
    } else {
      run(service, verb)
    }
  }

  const columns: DataViewColumn<ServiceView>[] = [
    {
      id: "name",
      header: t.columns.name,
      width: "minmax(12rem,2fr)",
      hideable: false,
      sortValue: (s) => s.name,
      cell: (s) => (
        <PrimaryCell
          icon={CogIcon}
          title={s.name}
          subtitle={s.unit !== s.name ? s.unit : undefined}
        />
      ),
    },
    {
      id: "state",
      header: t.columns.state,
      width: "max-content",
      sortValue: (s) => s.state,
      cell: (s) => <ServiceState state={s.state} />,
    },
    {
      id: "version",
      header: t.columns.version,
      width: "minmax(6rem,1fr)",
      hideBelow: "sm",
      sortValue: (s) => s.version,
      cell: (s) => <MutedCell mono>{s.version ?? "—"}</MutedCell>,
    },
    {
      id: "uptime",
      header: t.columns.uptime,
      width: "max-content",
      align: "right",
      hideBelow: "md",
      sortValue: (s) => s.uptime_seconds,
      cell: (s) => (
        <MutedCell className="tabular-nums">
          {s.uptime_seconds != null
            ? formatUptime(s.uptime_seconds, t.duration)
            : "—"}
        </MutedCell>
      ),
    },
  ]

  const filters: DataViewFilter<ServiceView>[] = [
    {
      id: "state",
      label: t.columns.state,
      pinned: true,
      options: (rows) =>
        [...new Set(rows.map((s) => s.state))].sort().map((value) => ({
          value,
          label: t.states[value] ?? value,
        })),
      value: (s) => s.state,
    },
  ]

  return (
    <>
      <DataView
        id="services"
        rows={services}
        columns={columns}
        filters={filters}
        // Short embedded lists (the mail page) skip search and filters.
        toolbar={services.length > 6}
        pageSize={0}
        getRowId={(s) => s.name}
        rowLabel={(s) => s.name}
        search={(s) => `${s.name} ${s.unit}`}
        searchPlaceholder={t.search}
        empty={{
          icon: <CogIcon />,
          title: t.empty.title,
          description: t.empty.description,
        }}
        rowActions={(s) => (
          <>
            {s.actions.includes("restart") ? (
              <RowQuickAction
                label={t.verbs.restart}
                icon={RotateCwIcon}
                disabled={action.isPending}
                onClick={() => select(s, "restart")}
              />
            ) : null}
            <RowActionsMenu
              label={t.actionsFor(s.name)}
              actions={[
                ...(s.testable
                  ? [
                      {
                        label: t.test,
                        icon: FlaskConicalIcon,
                        onSelect: () => setTesting(s.name),
                      },
                    ]
                  : []),
                ...(["start", "reload", "restart", "stop"] as const).map(
                  (verb) => ({
                    label: t.verbs[verb],
                    icon: VERB_ICONS[verb],
                    destructive: verb === "stop",
                    disabled: !s.actions.includes(verb) || action.isPending,
                    onSelect: () => select(s, verb),
                  })
                ),
              ]}
            />
          </>
        )}
      />
      <ConfirmDialog
        open={confirming !== null}
        onOpenChange={(open) => !open && setConfirming(null)}
        title={
          confirming
            ? t.confirm[confirming.verb].title(confirming.service.name)
            : ""
        }
        description={confirming ? t.confirm[confirming.verb].description : ""}
        submitLabel={confirming ? t.verbs[confirming.verb] : ""}
        destructive={confirming?.verb === "stop"}
        isPending={action.isPending}
        error={action.isError ? errorMessage(action.error) : null}
        onConfirm={() => confirming && run(confirming.service, confirming.verb)}
      />
      <ConfigTestDialog service={testing} onClose={() => setTesting(null)} />
    </>
  )
}
