import {
  DownloadIcon,
  PencilIcon,
  PlusIcon,
  SendIcon,
  Trash2Icon,
} from "lucide-react"
import { useState } from "react"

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
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { useMailRelayMutations, useMailRelays } from "../../hooks/use-relays"
import type { MailRelay } from "../../migration-types"
import { relayMessages } from "../../relay-messages"
import { RelayImportDialog } from "./relay-import-dialog"
import { RelayPeek } from "./relay-peek"

type Editing = MailRelay | "new" | null

/** Smarthosts: which outgoing mail leaves through another SMTP server. */
export function RelaysSection() {
  const t = useMessages(relayMessages).relays
  const errorMessage = useErrorMessage()
  const query = useMailRelays()
  const { remove } = useMailRelayMutations()
  const [editing, setEditing] = useState<Editing>(null)
  const [removing, setRemoving] = useState<MailRelay | null>(null)
  const [importing, setImporting] = useState(false)

  const columns: DataViewColumn<MailRelay>[] = [
    {
      id: "name",
      header: t.columns.name,
      width: "minmax(12rem,2fr)",
      hideable: false,
      sortValue: (r) => r.name,
      cell: (r) => (
        <PrimaryCell
          icon={SendIcon}
          title={r.name}
          subtitle={`${r.host}:${r.port}${r.username ? ` · ${r.username}` : ""}`}
        />
      ),
    },
    {
      id: "rules",
      header: t.columns.rules,
      width: "minmax(10rem,1fr)",
      cell: (r) => <RelayRules relay={r} />,
    },
    {
      id: "tls",
      header: t.columns.tls,
      width: "max-content",
      hideBelow: "md",
      sortValue: (r) => r.tls,
      cell: (r) => <MutedCell>{t.tls[r.tls] ?? r.tls}</MutedCell>,
    },
  ]

  return (
    <SectionCard
      title={t.title}
      description={t.description}
      as="div"
      bare
      actions={
        <>
          <Button variant="outline" onClick={() => setImporting(true)}>
            <DownloadIcon />
            {t.importAction}
          </Button>
          <Button variant="outline" onClick={() => setEditing("new")}>
            <PlusIcon />
            {t.add}
          </Button>
        </>
      }
    >
      <DataView
        id="mail-relays"
        urlPrefix="relay"
        query={query}
        columns={columns}
        getRowId={(r) => r.id}
        rowLabel={(r) => r.name}
        onRowClick={setEditing}
        search={(r) =>
          [r.name, r.host, ...r.recipient_domains, ...r.sender_domains].join(
            " "
          )
        }
        searchPlaceholder={t.search}
        defaultSort={{ id: "name", desc: false }}
        empty={{
          icon: <SendIcon />,
          title: t.empty.title,
          description: t.empty.description,
          action: (
            <Button onClick={() => setEditing("new")}>
              <PlusIcon />
              {t.add}
            </Button>
          ),
        }}
        rowActions={(r) => (
          <>
            <RowQuickAction
              label={t.edit}
              icon={PencilIcon}
              onClick={() => setEditing(r)}
            />
            <RowActionsMenu
              label={t.menu(r.name)}
              actions={[
                {
                  label: t.edit,
                  icon: PencilIcon,
                  onSelect: () => setEditing(r),
                },
                {
                  label: t.remove,
                  icon: Trash2Icon,
                  destructive: true,
                  onSelect: () => {
                    remove.reset()
                    setRemoving(r)
                  },
                },
              ]}
            />
          </>
        )}
      />
      <RelayPeek
        open={editing !== null}
        relay={editing === "new" ? null : editing}
        onClose={() => setEditing(null)}
      />
      <RelayImportDialog open={importing} onClose={() => setImporting(false)} />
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

/** "17 recipient domains · default", compact. */
function RelayRules({ relay: r }: { relay: MailRelay }) {
  const t = useMessages(relayMessages).relays.rules
  const parts = [
    r.recipient_domains.length > 0
      ? t.recipients(r.recipient_domains.length)
      : null,
    r.sender_domains.length > 0 ? t.senders(r.sender_domains.length) : null,
  ].filter(Boolean)
  if (parts.length === 0 && !r.is_default)
    return <MutedCell>{t.none}</MutedCell>
  return (
    <span
      className="flex min-w-0 items-center gap-2 text-sm whitespace-nowrap"
      title={[...r.recipient_domains, ...r.sender_domains].join(", ")}
    >
      {parts.length > 0 ? (
        <span className="truncate">{parts.join(" · ")}</span>
      ) : null}
      {r.is_default ? (
        <Badge size="sm" variant="info">
          {t.default}
        </Badge>
      ) : null}
    </span>
  )
}
