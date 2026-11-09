import {
  ArrowLeftRightIcon,
  ArrowRightToLineIcon,
  ClipboardCheckIcon,
  EyeIcon,
  GlobeIcon,
  PlusIcon,
  ServerIcon,
  Trash2Icon,
  Undo2Icon,
} from "lucide-react"
import { useState } from "react"

import { ConfirmDeleteDialog } from "@/components/shared/confirm-delete-dialog"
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
import { Button } from "@/components/ui/button"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import {
  useMailSources,
  useRemoteDomainMutations,
  useRemoteDomains,
} from "../../hooks/use-migration"
import { migrationMessages } from "../../migration-messages"
import { preflightMessages } from "../../preflight-messages"
import type { RemoteDomain } from "../../migration-types"
import { CutoverDialog, RollbackDialog } from "./cutover-dialogs"
import { PreflightPeek } from "./preflight-peek"
import { RemoteDomainPeek } from "./remote-domain-peek"
import { RemoteFormPeek } from "./remote-form-peek"
import { StateBadge } from "./state-badge"

type Form = RemoteDomain | "new" | null

/** Why the cutover is not possible yet, or `null`. */
export function cutoverBlock(d: {
  domain_id: number | null
  mail_enabled: boolean
  mailboxes: number
}): "needsSubscription" | "needsMailboxes" | null {
  if (d.domain_id === null) return "needsSubscription"
  return d.mail_enabled && d.mailboxes > 0 ? null : "needsMailboxes"
}

/** Where each domain's mail is: remote -> syncing -> final -> local. */
export function RemoteSection() {
  const all = useMessages(migrationMessages)
  const t = all.remote
  const pf = useMessages(preflightMessages)
  const errorMessage = useErrorMessage()
  const query = useRemoteDomains()
  const sources = useMailSources()
  const { remove } = useRemoteDomainMutations()
  const [form, setForm] = useState<Form>(null)
  const [detail, setDetail] = useState<number | null>(null)
  const [cutover, setCutover] = useState<RemoteDomain | null>(null)
  const [rollback, setRollback] = useState<RemoteDomain | null>(null)
  const [removing, setRemoving] = useState<RemoteDomain | null>(null)
  const [preflight, setPreflight] = useState<RemoteDomain | null>(null)
  const noSource = sources.isSuccess && sources.data.length === 0

  const columns: DataViewColumn<RemoteDomain>[] = [
    {
      id: "name",
      header: t.columns.name,
      width: "minmax(12rem,2fr)",
      hideable: false,
      sortValue: (d) => d.name,
      cell: (d) => (
        <PrimaryCell
          icon={GlobeIcon}
          title={d.name}
          subtitle={
            d.progress ??
            (d.last_sync_error ? (
              <span className="text-error">{d.last_sync_error}</span>
            ) : undefined)
          }
        />
      ),
    },
    {
      id: "source",
      header: t.columns.source,
      width: "max-content",
      hideBelow: "md",
      sortValue: (d) => d.source,
      cell: (d) => <MutedCell>{d.source}</MutedCell>,
    },
    {
      id: "state",
      header: t.columns.state,
      width: "max-content",
      sortValue: (d) => d.state,
      cell: (d) => <StateBadge state={d.state} />,
    },
    {
      id: "mailboxes",
      header: t.columns.mailboxes,
      width: "max-content",
      align: "right",
      hideBelow: "sm",
      sortValue: (d) => d.mailboxes,
      cell: (d) => (
        <MutedCell className="tabular-nums">{d.mailboxes}</MutedCell>
      ),
    },
    {
      id: "lastSync",
      header: t.columns.lastSync,
      width: "max-content",
      hideBelow: "lg",
      sortValue: (d) => d.last_sync_at ?? "",
      cell: (d) => <DateCell value={d.last_sync_at} relative />,
    },
  ]

  const filters: DataViewFilter<RemoteDomain>[] = [
    {
      id: "state",
      label: t.columns.state,
      pinned: true,
      options: (["remote", "syncing", "final", "local"] as const).map(
        (value) => ({
          value,
          label: all.states[value],
        })
      ),
      value: (d) => d.state,
    },
  ]

  function actions(d: RemoteDomain) {
    const block = cutoverBlock(d)
    const list = [
      { label: t.open, icon: EyeIcon, onSelect: () => setDetail(d.id) },
      {
        label: pf.action,
        icon: ClipboardCheckIcon,
        onSelect: () => setPreflight(d),
      },
    ]
    if (d.state === "remote") {
      list.push(
        {
          label: t.cutover,
          icon: ArrowRightToLineIcon,
          onSelect: () => setCutover(d),
          ...(block ? { disabled: true } : {}),
        } as (typeof list)[number],
        {
          label: t.changeSource,
          icon: ServerIcon,
          onSelect: () => setForm(d),
        }
      )
    }
    if (d.state === "local") {
      list.push({
        label: t.rollback,
        icon: Undo2Icon,
        onSelect: () => setRollback(d),
      })
    }
    return list
  }

  return (
    <SectionCard
      title={t.title}
      description={t.description}
      as="div"
      bare
      actions={
        <Button
          variant="outline"
          disabled={noSource}
          title={noSource ? t.empty.needSource : undefined}
          onClick={() => setForm("new")}
        >
          <PlusIcon />
          {t.add}
        </Button>
      }
    >
      <DataView
        id="mail-remote"
        query={query}
        columns={columns}
        filters={filters}
        getRowId={(d) => d.id}
        rowLabel={(d) => d.name}
        onRowClick={(d) => setDetail(d.id)}
        search={(d) => `${d.name} ${d.source}`}
        searchPlaceholder={t.search}
        defaultSort={{ id: "name", desc: false }}
        empty={{
          icon: <ArrowLeftRightIcon />,
          title: t.empty.title,
          description: noSource ? t.empty.needSource : t.empty.description,
          action: noSource ? undefined : (
            <Button onClick={() => setForm("new")}>
              <PlusIcon />
              {t.add}
            </Button>
          ),
        }}
        rowActions={(d) => (
          <>
            {d.state === "remote" && cutoverBlock(d) === null ? (
              <Button
                variant="outline"
                size="sm"
                className="hidden lg:inline-flex"
                onClick={() => setCutover(d)}
              >
                {t.cutover}
              </Button>
            ) : null}
            <RowActionsMenu
              label={t.menu(d.name)}
              actions={[
                ...actions(d),
                {
                  label: t.remove,
                  icon: Trash2Icon,
                  destructive: true,
                  onSelect: () => {
                    remove.reset()
                    setRemoving(d)
                  },
                },
              ]}
            />
          </>
        )}
      />
      <RemoteFormPeek
        open={form !== null}
        domain={form === "new" ? null : form}
        onClose={() => setForm(null)}
      />
      <RemoteDomainPeek id={detail} onClose={() => setDetail(null)} />
      <PreflightPeek domain={preflight} onClose={() => setPreflight(null)} />
      <CutoverDialog target={cutover} onClose={() => setCutover(null)} />
      <RollbackDialog target={rollback} onClose={() => setRollback(null)} />
      <ConfirmDeleteDialog
        key={removing?.id}
        open={removing !== null}
        onOpenChange={(open) => !open && setRemoving(null)}
        title={t.removeDialog.title(removing?.name ?? "")}
        description={t.removeDialog.description}
        consequences={t.removeDialog.consequences}
        confirmValue={removing?.name ?? ""}
        confirmLabel={t.removeDialog.confirm(removing?.name ?? "")}
        submitLabel={t.removeDialog.submit}
        isPending={remove.isPending}
        error={remove.isError ? errorMessage(remove.error) : null}
        onConfirm={() =>
          removing &&
          remove.mutate(
            { id: removing.id, name: removing.name },
            { onSuccess: () => setRemoving(null) }
          )
        }
      />
    </SectionCard>
  )
}
