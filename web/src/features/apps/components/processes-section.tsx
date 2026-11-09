import {
  CogIcon,
  PencilIcon,
  PlayIcon,
  PlusIcon,
  RotateCwIcon,
  ScrollTextIcon,
  SquareIcon,
  Trash2Icon,
} from "lucide-react"
import { useState } from "react"
import { toast } from "sonner"

import {
  DataView,
  MutedCell,
  PrimaryCell,
  type DataViewColumn,
} from "@/components/shared/data-view"
import { ConfirmDeleteDialog } from "@/components/shared/confirm-delete-dialog"
import { RowActionsMenu } from "@/components/shared/row-actions-menu"
import { SectionCard } from "@/components/shared/section-card"
import { Button } from "@/components/ui/button"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import type { AppVerb } from "../api"
import { useProcessMutations } from "../hooks/use-apps"
import { appsMessages } from "../messages"
import type { App, ProcessView } from "../types"
import { AppLogsPeek } from "./app-logs-peek"
import { AppStateBadge } from "./badges"
import { ProcessDialog } from "./process-dialog"

/** Server-side limit of extra processes per site. */
const MAX_PROCESSES = 10

export type ProcessPanel =
  { kind: "add" } | { kind: "edit" | "logs" | "remove"; name: string }

type ProcessesSectionProps = {
  app: App
  suspended?: boolean
  onOpen: (panel: ProcessPanel) => void
}

/**
 * Extra processes of a Node.js site (workers, a second server behind a path), listed inside the
 * runtime peek. Every action is its own request, never a submit of the runtime form; the dialogs
 * live in `ProcessPanels`, outside that form.
 */
export function ProcessesSection({
  app,
  suspended = false,
  onOpen,
}: ProcessesSectionProps) {
  const t = useMessages(appsMessages)
  const p = t.processes
  const { control } = useProcessMutations(app.subscription_id)
  const errorMessage = useErrorMessage()

  const run = (name: string, verb: AppVerb) =>
    control.mutate(
      { domainId: app.domain_id, name, verb },
      { onError: (error) => toast.error(errorMessage(error)) }
    )

  const columns: DataViewColumn<ProcessView>[] = [
    {
      id: "process",
      header: p.columns.process,
      width: "minmax(10rem,2fr)",
      hideable: false,
      cell: (proc) => (
        <PrimaryCell
          title={proc.name}
          subtitle={<span className="font-mono">{proc.command}</span>}
        />
      ),
    },
    {
      id: "routes",
      header: p.columns.routes,
      width: "minmax(7rem,1fr)",
      cell: (proc) => <PortAndRoutes proc={proc} />,
    },
    {
      id: "state",
      header: p.columns.state,
      width: "max-content",
      cell: (proc) => (
        <div className="flex flex-col items-start gap-0.5">
          {proc.status ? <AppStateBadge status={proc.status} /> : null}
          <span className="text-[13px] leading-[18px] whitespace-nowrap text-secondary">
            {!proc.running
              ? p.wanted.stopped
              : app.running
                ? p.wanted.running
                : p.appStopped}
          </span>
        </div>
      ),
    },
  ]

  const add = (
    <Button
      type="button"
      variant="outline"
      disabled={app.processes.length >= MAX_PROCESSES}
      onClick={() => onOpen({ kind: "add" })}
    >
      <PlusIcon strokeWidth={1.5} />
      {p.add}
    </Button>
  )

  return (
    <SectionCard
      title={p.title}
      description={p.description}
      as="ul"
      variant="bare"
      actions={app.processes.length > 0 ? add : null}
    >
      <li>
        <DataView
          id="app-processes"
          urlPrefix="proc"
          rows={app.processes}
          columns={columns}
          getRowId={(proc) => proc.name}
          rowLabel={(proc) => proc.name}
          onRowClick={(proc) => onOpen({ kind: "edit", name: proc.name })}
          toolbar={false}
          pageSize={0}
          empty={{
            icon: <CogIcon />,
            title: p.empty,
            description: p.emptyHint,
            action: add,
          }}
          rowActions={(proc) => (
            <RowActionsMenu
              label={p.menu(proc.name)}
              actions={[
                {
                  label: p.edit,
                  icon: PencilIcon,
                  onSelect: () => onOpen({ kind: "edit", name: proc.name }),
                },
                {
                  label: t.actions.start,
                  icon: PlayIcon,
                  disabled: suspended || control.isPending,
                  onSelect: () => run(proc.name, "start"),
                },
                {
                  label: t.actions.restart,
                  icon: RotateCwIcon,
                  disabled: suspended || control.isPending,
                  onSelect: () => run(proc.name, "restart"),
                },
                {
                  label: t.actions.stop,
                  icon: SquareIcon,
                  disabled: control.isPending,
                  onSelect: () => run(proc.name, "stop"),
                },
                {
                  label: t.actions.logs,
                  icon: ScrollTextIcon,
                  onSelect: () => onOpen({ kind: "logs", name: proc.name }),
                },
                {
                  label: p.remove,
                  icon: Trash2Icon,
                  destructive: true,
                  onSelect: () => onOpen({ kind: "remove", name: proc.name }),
                },
              ]}
            />
          )}
        />
      </li>
    </SectionCard>
  )
}

/** `:20005` over one muted line per route (`/api/ → :20005 · strip`, `= /health → :20005`). */
function PortAndRoutes({ proc }: { proc: ProcessView }) {
  const p = useMessages(appsMessages).processes
  if (proc.port === null) {
    return <MutedCell>{p.noPort}</MutedCell>
  }
  return (
    <div className="flex min-w-0 flex-col">
      <span className="text-sm leading-[18px] tabular-nums">:{proc.port}</span>
      {proc.routes.map((r) => (
        <span
          key={`${r.exact ? "=" : ""}${r.path}`}
          className="truncate text-[13px] leading-[18px] text-secondary tabular-nums"
        >
          {r.exact ? <span title={p.exactTitle}>= </span> : null}
          {r.path} → :{proc.port}
          {r.strip_prefix ? (
            <span title={p.stripTitle}> · {p.strip}</span>
          ) : null}
        </span>
      ))}
    </div>
  )
}

/** The add/edit dialog, the logs peek and the remove confirmation of one site's processes. */
export function ProcessPanels({
  app,
  panel,
  generation,
  onClose,
}: {
  app: App
  panel: ProcessPanel | null
  /** Bump to reset the add/edit form each time it opens. */
  generation: number
  onClose: () => void
}) {
  const p = useMessages(appsMessages).processes
  const { remove } = useProcessMutations(app.subscription_id)
  const errorMessage = useErrorMessage()
  const current =
    panel && panel.kind !== "add"
      ? app.processes.find((proc) => proc.name === panel.name)
      : undefined
  const onOpenChange = (next: boolean) => (next ? null : onClose())
  // Keep the last process's name so the logs peek keeps its title while it closes.
  const [logsName, setLogsName] = useState<string | null>(null)
  if (panel?.kind === "logs" && panel.name !== logsName) setLogsName(panel.name)

  return (
    <>
      {panel?.kind === "add" ? (
        <ProcessDialog
          key={`add-${generation}`}
          app={app}
          open
          onOpenChange={onOpenChange}
        />
      ) : null}
      {panel?.kind === "edit" && current ? (
        <ProcessDialog
          key={`edit-${current.name}-${generation}`}
          app={app}
          process={current}
          open
          onOpenChange={onOpenChange}
        />
      ) : null}
      <AppLogsPeek
        app={app}
        process={logsName ?? undefined}
        open={panel?.kind === "logs" && current !== undefined}
        onOpenChange={onOpenChange}
      />
      {current ? (
        <ConfirmDeleteDialog
          open={panel?.kind === "remove"}
          onOpenChange={(next) => {
            if (!next) {
              remove.reset()
              onClose()
            }
          }}
          title={p.removeDialog.title(current.name)}
          description={p.removeDialog.description}
          consequences={p.removeDialog.consequences(current.unit)}
          confirmValue={current.name}
          confirmLabel={p.removeDialog.confirm(current.name)}
          submitLabel={p.removeDialog.submit}
          isPending={remove.isPending}
          error={remove.isError ? errorMessage(remove.error) : null}
          onConfirm={() =>
            remove.mutate(
              { domainId: app.domain_id, name: current.name },
              {
                onSuccess: () => {
                  remove.reset()
                  onClose()
                },
              }
            )
          }
        />
      ) : null}
    </>
  )
}
