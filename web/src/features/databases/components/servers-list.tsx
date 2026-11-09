import type { UseQueryResult } from "@tanstack/react-query"
import {
  DatabaseIcon,
  PlugZapIcon,
  SettingsIcon,
  Trash2Icon,
} from "lucide-react"
import { useState } from "react"
import { toast } from "sonner"

import { ConfirmDeleteDialog } from "@/components/shared/confirm-delete-dialog"
import { ConfirmDialog } from "@/components/shared/confirm-dialog"
import {
  DataView,
  MutedCell,
  PrimaryCell,
  RowQuickAction,
  type DataViewColumn,
} from "@/components/shared/data-view"
import { RowActionsMenu } from "@/components/shared/row-actions-menu"
import { useMessages } from "@/i18n"
import { ApiError } from "@/lib/api-client"
import { useErrorMessage } from "@/lib/use-error-message"

import {
  useClearDatabaseServer,
  useTestDatabaseServer,
} from "../hooks/use-database-servers"
import { databaseLabels } from "../lib/database-names"
import { databasesMessages } from "../messages"
import type { DatabaseEngine, DatabaseServer } from "../types"
import { ServerDialog } from "./server-dialog"
import { ServerStatusBadge } from "./server-status-badge"

/** One row per engine: status, address, version, database count; configure, test, remove in `…`. */
export function ServersList({
  query,
}: {
  query: UseQueryResult<DatabaseServer[]>
}) {
  const servers = query.data ?? []
  const t = useMessages(databasesMessages)
  const s = t.servers
  const errorMessage = useErrorMessage()
  const test = useTestDatabaseServer()
  const clear = useClearDatabaseServer()
  const [configuring, setConfiguring] = useState<DatabaseEngine | null>(null)
  const [removing, setRemoving] = useState<DatabaseEngine | null>(null)
  // The environment fallback is another server: removing needs a typed confirmation + force.
  const [forcing, setForcing] = useState<DatabaseEngine | null>(null)

  function runTest(engine: DatabaseEngine) {
    const name = t.engines[engine]
    test.mutate(engine, {
      onSuccess: (result) =>
        result.status === "ok"
          ? toast.success(s.testOk(name, result.version))
          : toast.error(s.testFailed(name, result.error)),
      onError: (error) => toast.error(errorMessage(error)),
    })
  }

  const columns: DataViewColumn<DatabaseServer>[] = [
    {
      id: "engine",
      header: s.columns.engine,
      width: "minmax(12rem,2fr)",
      hideable: false,
      cell: (row) => (
        <PrimaryCell
          icon={DatabaseIcon}
          title={t.engines[row.engine]}
          subtitle={row.version ?? undefined}
        />
      ),
      sortValue: (row) => t.engines[row.engine],
    },
    {
      id: "status",
      header: s.columns.status,
      width: "max-content",
      cell: (row) => (
        <div className="flex flex-col items-start gap-1">
          <ServerStatusBadge status={row.status} />
          {row.status === "error" && row.error ? (
            <span className="max-w-xs text-xs break-words text-secondary">
              {row.error}
            </span>
          ) : null}
        </div>
      ),
      sortValue: (row) => row.status,
    },
    {
      id: "address",
      header: s.columns.address,
      width: "minmax(8rem,1fr)",
      hideBelow: "md",
      cell: (row) => (
        <MutedCell mono>{row.host ? `${row.host}:${row.port}` : "—"}</MutedCell>
      ),
      sortValue: (row) => row.host,
    },
    {
      id: "version",
      header: s.columns.version,
      width: "max-content",
      hideBelow: "lg",
      cell: (row) => <MutedCell>{row.version ?? "—"}</MutedCell>,
      sortValue: (row) => row.version,
    },
    {
      id: "databases",
      header: s.columns.databases,
      width: "max-content",
      align: "right",
      hideBelow: "sm",
      cell: (row) => (
        <MutedCell className="tabular-nums">
          {row.configured ? row.databases : "—"}
        </MutedCell>
      ),
      sortValue: (row) => (row.configured ? row.databases : null),
    },
  ]

  const configuringServer = servers.find((x) => x.engine === configuring)
  const removingName = removing ? t.engines[removing] : ""
  const forcingServer = servers.find((x) => x.engine === forcing)

  return (
    <>
      <DataView
        id="database-servers"
        query={query}
        columns={columns}
        toolbar={false}
        pageSize={0}
        getRowId={(row) => row.engine}
        rowLabel={(row) => t.engines[row.engine]}
        empty={{
          icon: <DatabaseIcon />,
          title: s.empty.title,
          description: s.empty.description,
        }}
        rowActions={(row) => (
          <>
            <RowQuickAction
              label={s.configure}
              icon={SettingsIcon}
              onClick={() => setConfiguring(row.engine)}
            />
            <RowActionsMenu
              label={t.actions.menu(t.engines[row.engine])}
              actions={[
                {
                  label: s.configure,
                  icon: SettingsIcon,
                  onSelect: () => setConfiguring(row.engine),
                },
                {
                  label: s.test,
                  icon: PlugZapIcon,
                  disabled: !row.configured || test.isPending,
                  onSelect: () => runTest(row.engine),
                },
                ...(row.source === "settings"
                  ? [
                      {
                        label: s.remove,
                        icon: Trash2Icon,
                        destructive: true,
                        onSelect: () => {
                          clear.reset()
                          setRemoving(row.engine)
                        },
                      },
                    ]
                  : []),
              ]}
            />
          </>
        )}
      />
      {configuringServer ? (
        <ServerDialog
          server={configuringServer}
          onClose={() => setConfiguring(null)}
        />
      ) : null}
      <ConfirmDialog
        open={removing !== null}
        onOpenChange={(open) => !open && setRemoving(null)}
        title={s.removeDialog.title(removingName)}
        description={s.removeDialog.description}
        submitLabel={s.removeDialog.submit}
        destructive
        isPending={clear.isPending}
        error={clear.isError ? errorMessage(clear.error) : null}
        onConfirm={() =>
          removing &&
          clear.mutate(
            { engine: removing, force: false },
            {
              onSuccess: () => setRemoving(null),
              onError: (error) => {
                if (
                  error instanceof ApiError &&
                  error.code === "database_server_in_use"
                ) {
                  clear.reset()
                  setForcing(removing)
                  setRemoving(null)
                }
              },
            }
          )
        }
      />
      {forcingServer ? (
        <ConfirmDeleteDialog
          open
          onOpenChange={(open) => !open && setForcing(null)}
          title={s.removeChange.title(t.engines[forcingServer.engine])}
          description={s.removeChange.description(
            `${forcingServer.host}:${forcingServer.port}`
          )}
          consequences={databaseLabels(
            forcingServer.customer_databases,
            s.change.more
          )}
          confirmValue={forcingServer.host ?? ""}
          confirmLabel={s.removeChange.confirm(forcingServer.host ?? "")}
          submitLabel={s.removeChange.submit}
          isPending={clear.isPending}
          error={clear.isError ? errorMessage(clear.error) : null}
          onConfirm={() =>
            clear.mutate(
              { engine: forcingServer.engine, force: true },
              { onSuccess: () => setForcing(null) }
            )
          }
        />
      ) : null}
    </>
  )
}
