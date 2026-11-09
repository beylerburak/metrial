import {
  CircleAlertIcon,
  CircleCheckIcon,
  PencilIcon,
  PlusIcon,
  SendIcon,
  ServerIcon,
  Trash2Icon,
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
} from "@/components/shared/data-view"
import { RowActionsMenu } from "@/components/shared/row-actions-menu"
import { SectionCard } from "@/components/shared/section-card"
import { Button } from "@/components/ui/button"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import { commonMessages, useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import {
  useMailSourceMutations,
  useMailSources,
} from "../../hooks/use-migration"
import { migrationMessages } from "../../migration-messages"
import type { MailSource, MailSourceTest } from "../../migration-types"
import { SourcePeek } from "./source-peek"

type Editing = MailSource | "new" | null

/** Old mail servers: where logins are proxied, mail relayed and the final copy read from. */
export function SourcesSection() {
  const t = useMessages(migrationMessages).sources
  const errorMessage = useErrorMessage()
  const query = useMailSources()
  const { test, remove } = useMailSourceMutations()
  const [editing, setEditing] = useState<Editing>(null)
  const [removing, setRemoving] = useState<MailSource | null>(null)
  const [report, setReport] = useState<{
    source: MailSource
    result: MailSourceTest
  } | null>(null)

  function runTest(source: MailSource) {
    test.mutate(source.id, {
      onSuccess: (result) =>
        result.ok
          ? toast.success(t.testOk(source.name))
          : setReport({ source, result }),
      onError: (error) => toast.error(errorMessage(error)),
    })
  }

  const columns: DataViewColumn<MailSource>[] = [
    {
      id: "name",
      header: t.columns.name,
      width: "minmax(12rem,2fr)",
      hideable: false,
      sortValue: (s) => s.name,
      cell: (s) => (
        <PrimaryCell icon={ServerIcon} title={s.name} subtitle={s.host} />
      ),
    },
    {
      id: "sync",
      header: t.columns.sync,
      width: "max-content",
      hideBelow: "md",
      sortValue: (s) => s.sync_method,
      cell: (s) => (
        <MutedCell>
          {t.syncMethods[s.sync_method] ?? s.sync_method}
          {s.sync_method === "staged" && s.staging_dir ? (
            <span className="block text-[13px] leading-[18px]">
              {s.staging_dir}
            </span>
          ) : null}
        </MutedCell>
      ),
    },
    {
      id: "domains",
      header: t.columns.domains,
      width: "max-content",
      align: "right",
      sortValue: (s) => s.domains,
      cell: (s) => <MutedCell className="tabular-nums">{s.domains}</MutedCell>,
    },
  ]

  return (
    <SectionCard
      title={t.title}
      description={t.description}
      as="div"
      bare
      actions={
        <Button variant="outline" onClick={() => setEditing("new")}>
          <PlusIcon />
          {t.add}
        </Button>
      }
    >
      <DataView
        id="mail-sources"
        query={query}
        columns={columns}
        getRowId={(s) => s.id}
        rowLabel={(s) => s.name}
        onRowClick={setEditing}
        search={(s) => `${s.name} ${s.host}`}
        searchPlaceholder={t.search}
        defaultSort={{ id: "name", desc: false }}
        empty={{
          icon: <ServerIcon />,
          title: t.empty.title,
          description: t.empty.description,
          action: (
            <Button onClick={() => setEditing("new")}>
              <PlusIcon />
              {t.add}
            </Button>
          ),
        }}
        rowActions={(s) => (
          <>
            <RowQuickAction
              label={t.edit}
              icon={PencilIcon}
              onClick={() => setEditing(s)}
            />
            <RowActionsMenu
              label={t.menu(s.name)}
              actions={[
                {
                  label: t.test,
                  icon: SendIcon,
                  disabled: test.isPending,
                  onSelect: () => runTest(s),
                },
                {
                  label: t.edit,
                  icon: PencilIcon,
                  onSelect: () => setEditing(s),
                },
                {
                  label: t.remove,
                  icon: Trash2Icon,
                  destructive: true,
                  onSelect: () => {
                    remove.reset()
                    setRemoving(s)
                  },
                },
              ]}
            />
          </>
        )}
      />
      <SourcePeek
        open={editing !== null}
        source={editing === "new" ? null : editing}
        onClose={() => setEditing(null)}
      />
      <TestReport report={report} onClose={() => setReport(null)} />
      <ConfirmDialog
        open={removing !== null}
        onOpenChange={(open) => !open && setRemoving(null)}
        title={t.removeDialog.title(removing?.name ?? "")}
        description={t.removeDialog.description}
        submitLabel={t.removeDialog.submit}
        destructive
        isPending={remove.isPending}
        error={remove.isError ? errorMessage(remove.error) : null}
        onConfirm={() =>
          removing &&
          remove.mutate(removing.id, { onSuccess: () => setRemoving(null) })
        }
      />
    </SectionCard>
  )
}

/** A failed connection test: one line per service. */
function TestReport({
  report,
  onClose,
}: {
  report: { source: MailSource; result: MailSourceTest } | null
  onClose: () => void
}) {
  const t = useMessages(migrationMessages).sources
  const common = useMessages(commonMessages)
  return (
    <Dialog open={report !== null} onOpenChange={(open) => !open && onClose()}>
      <DialogContent className="sm:max-w-md">
        <DialogHeader>
          <DialogTitle>{t.testTitle(report?.source.name ?? "")}</DialogTitle>
          <DialogDescription className="sr-only">
            {report?.source.host}
          </DialogDescription>
        </DialogHeader>
        <ul className="m-0 flex list-none flex-col gap-2 p-0">
          {report?.result.checks.map((c) => (
            <li key={c.service} className="flex items-start gap-2 text-sm">
              {c.ok ? (
                <CircleCheckIcon
                  strokeWidth={1.5}
                  className="mt-0.5 size-4 shrink-0 text-green-700"
                />
              ) : (
                <CircleAlertIcon
                  strokeWidth={1.5}
                  className="mt-0.5 size-4 shrink-0 text-error"
                />
              )}
              <span className="min-w-0">
                <span className="font-medium">
                  {t.services[c.service]} :{c.port}
                </span>
                <span className="block text-[13px] leading-[18px] text-secondary">
                  {c.detail}
                </span>
              </span>
            </li>
          ))}
        </ul>
        <DialogFooter>
          <Button variant="outline" onClick={onClose}>
            {common.close}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
