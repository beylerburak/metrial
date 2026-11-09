import {
  FolderIcon,
  GlobeIcon,
  KeyRoundIcon,
  MailIcon,
  SendIcon,
} from "lucide-react"
import { useState } from "react"

import { CopyButton } from "@/components/shared/copy-button"
import {
  DataView,
  MutedCell,
  PrimaryCell,
  type DataViewColumn,
} from "@/components/shared/data-view"
import {
  SectionCard,
  SectionDescription,
} from "@/components/shared/section-card"
import { Badge } from "@/components/ui/badge"
import { useMessages } from "@/i18n"

import type {
  DnsChange,
  FolderNumbers,
  FolderStatus,
  MailboxDiff,
  MailRelay,
  ProtocolCount,
  SourceRelayRule,
} from "../../migration-types"
import { preflightMessages } from "../../preflight-messages"

const num = (n: number) => (
  <span className="text-sm whitespace-nowrap tabular-nums">{n}</span>
)

/** Two short lines in one cell (value over a muted detail). */
function Stacked({ top, bottom }: { top: string; bottom?: string }) {
  return (
    <span className="flex min-w-0 flex-col text-sm leading-[18px]">
      <span className="truncate">{top}</span>
      {bottom ? (
        <span className="truncate text-[13px] text-secondary">{bottom}</span>
      ) : null}
    </span>
  )
}

export function ProtocolsTable({
  protocols,
}: {
  protocols: ProtocolCount[] | null
}) {
  const t = useMessages(preflightMessages).protocols
  const columns: DataViewColumn<ProtocolCount>[] = [
    {
      id: "protocol",
      header: t.columns.protocol,
      width: "minmax(8rem,1.5fr)",
      hideable: false,
      sortValue: (p) => `${p.protocol} ${p.method}`,
      cell: (p) => (
        <PrimaryCell
          icon={KeyRoundIcon}
          title={p.protocol.toUpperCase()}
          subtitle={p.method}
        />
      ),
    },
    {
      id: "transport",
      header: t.columns.transport,
      width: "minmax(7rem,1fr)",
      sortValue: (p) => p.transport,
      cell: (p) => (
        <Stacked
          top={t.transports[p.transport] ?? p.transport}
          bottom={t.origins[p.origin] ?? p.origin}
        />
      ),
    },
    {
      id: "logins",
      header: t.columns.logins,
      width: "max-content",
      align: "right",
      sortValue: (p) => p.logins,
      cell: (p) => num(p.logins),
    },
    {
      id: "users",
      header: t.columns.users,
      width: "max-content",
      align: "right",
      sortValue: (p) => p.users,
      cell: (p) => num(p.users),
    },
  ]
  return (
    <SectionCard
      title={t.title}
      description={t.description}
      as="div"
      variant="bare"
    >
      {protocols === null ? (
        <SectionDescription>{t.unknown}</SectionDescription>
      ) : (
        <DataView
          id="preflight-protocols"
          urlPrefix="pfp"
          rows={protocols}
          columns={columns}
          getRowId={(p) =>
            `${p.protocol}-${p.method}-${p.transport}-${p.origin}`
          }
          defaultSort={{ id: "logins", desc: true }}
          toolbar={false}
          pageSize={0}
          empty={{ icon: <KeyRoundIcon />, title: t.empty }}
        />
      )}
    </SectionCard>
  )
}

export function RelayRulesTable({
  rules,
  here,
}: {
  rules: SourceRelayRule[]
  here: MailRelay[]
}) {
  const t = useMessages(preflightMessages).relays
  const columns: DataViewColumn<SourceRelayRule>[] = [
    {
      id: "rule",
      header: t.columns.rule,
      width: "minmax(10rem,1.5fr)",
      hideable: false,
      sortValue: (r) => `${r.kind} ${r.domain}`,
      cell: (r) => (
        <PrimaryCell
          icon={SendIcon}
          title={r.kind === "default" ? t.kinds.default : r.domain}
          subtitle={r.kind === "default" ? undefined : t.kinds[r.kind]}
        />
      ),
    },
    {
      id: "relay",
      header: t.columns.relay,
      width: "minmax(8rem,1fr)",
      sortValue: (r) => r.relay,
      cell: (r) => (
        <Stacked top={r.relay} bottom={r.has_login ? t.login : undefined} />
      ),
    },
    {
      id: "status",
      header: t.columns.status,
      width: "max-content",
      sortValue: (r) => r.covered,
      cell: (r) => (
        <Badge size="sm" variant={r.covered ? "success" : "warning"}>
          {r.covered ? t.covered : t.missing}
        </Badge>
      ),
    },
  ]
  return (
    <SectionCard
      title={t.title}
      description={t.description}
      as="div"
      variant="bare"
    >
      <DataView
        id="preflight-relays"
        urlPrefix="pfr"
        rows={rules}
        columns={columns}
        getRowId={(r) => `${r.kind}-${r.domain}-${r.relay}`}
        defaultSort={{ id: "rule", desc: false }}
        toolbar={false}
        pageSize={0}
        empty={{ icon: <SendIcon />, title: t.empty }}
      />
      <SectionDescription>
        {here.length > 0
          ? t.here(
              here.map((r) => `${r.name} (${r.host}:${r.port})`).join(", ")
            )
          : t.noneHere}
      </SectionDescription>
    </SectionCard>
  )
}

const ACTION_VARIANT = {
  ok: "success",
  change: "warning",
  add: "info",
  keep: "purple",
} as const

export function DnsTable({ changes }: { changes: DnsChange[] }) {
  const t = useMessages(preflightMessages).dns
  const columns: DataViewColumn<DnsChange>[] = [
    {
      id: "name",
      header: t.columns.name,
      width: "minmax(11rem,1.6fr)",
      hideable: false,
      sortValue: (d) => `${d.name} ${d.type}`,
      cell: (d) => (
        <PrimaryCell
          icon={GlobeIcon}
          title={`${d.type} ${d.name}`}
          subtitle={d.note ?? undefined}
        />
      ),
    },
    {
      id: "values",
      header: `${t.columns.current} → ${t.columns.wanted}`,
      width: "minmax(7rem,1fr)",
      cell: (d) => {
        const current = d.current.join(", ") || t.none
        const wanted =
          d.wanted && (d.action === "change" || d.action === "add")
            ? d.wanted
            : null
        return (
          <span
            className="flex min-w-0 flex-col font-mono text-xs leading-[18px]"
            title={wanted ? `${current}\n→ ${wanted}` : current}
          >
            <span className="truncate text-secondary">{current}</span>
            {wanted ? <span className="truncate">→ {wanted}</span> : null}
          </span>
        )
      },
    },
    {
      id: "action",
      header: t.columns.action,
      width: "max-content",
      sortValue: (d) => d.action,
      cell: (d) => (
        <Badge size="sm" variant={ACTION_VARIANT[d.action] ?? "secondary"}>
          {t.actions[d.action] ?? d.action}
        </Badge>
      ),
    },
  ]
  return (
    <SectionCard
      title={t.title}
      description={t.description}
      as="div"
      variant="bare"
    >
      <DataView
        id="preflight-dns"
        urlPrefix="pfd"
        rows={changes}
        columns={columns}
        getRowId={(d) => `${d.type}-${d.name}-${d.wanted}-${d.action}`}
        rowActions={(d) =>
          d.wanted ? (
            <CopyButton
              value={d.wanted}
              label={t.copy}
              copiedLabel={t.copied}
            />
          ) : null
        }
        toolbar={false}
        pageSize={0}
        empty={{ icon: <GlobeIcon />, title: t.empty }}
      />
    </SectionCard>
  )
}

export function SyncTable({ mailboxes }: { mailboxes: MailboxDiff[] }) {
  const t = useMessages(preflightMessages).sync
  const [open, setOpen] = useState<string | null>(null)
  const selected = mailboxes.find((m) => m.address === open) ?? null
  const columns: DataViewColumn<MailboxDiff>[] = [
    {
      id: "address",
      header: t.columns.address,
      width: "minmax(10rem,2fr)",
      hideable: false,
      sortValue: (m) => m.address,
      cell: (m) => (
        <PrimaryCell
          icon={MailIcon}
          title={m.address}
          subtitle={
            m.error ? <span className="text-error">{m.error}</span> : m.layout
          }
        />
      ),
    },
    {
      id: "toCopy",
      header: t.columns.toCopy,
      width: "max-content",
      align: "right",
      sortValue: (m) => m.to_copy,
      cell: (m) => num(m.to_copy),
    },
    {
      id: "uidvalidity",
      header: t.columns.uidvalidity,
      width: "max-content",
      align: "right",
      hideBelow: "sm",
      sortValue: (m) => m.uidvalidity_changes,
      cell: (m) => num(m.uidvalidity_changes),
    },
    {
      id: "status",
      header: t.columns.status,
      width: "max-content",
      sortValue: (m) => m.ok,
      cell: (m) => (
        <Badge size="sm" variant={m.ok ? "success" : "destructive"}>
          {m.ok ? t.ok : t.failed}
        </Badge>
      ),
    },
  ]
  return (
    <SectionCard
      title={t.title}
      description={mailboxes.length > 0 ? t.description : undefined}
      as="div"
      variant="bare"
    >
      {mailboxes.length === 0 ? (
        <SectionDescription>{t.empty}</SectionDescription>
      ) : (
        <>
          <DataView
            id="preflight-sync"
            urlPrefix="pfs"
            rows={mailboxes}
            columns={columns}
            getRowId={(m) => m.address}
            rowLabel={(m) => m.address}
            onRowClick={(m) =>
              setOpen((cur) => (cur === m.address ? null : m.address))
            }
            defaultSort={{ id: "address", desc: false }}
            toolbar={false}
            pageSize={0}
            empty={{ icon: <MailIcon />, title: t.empty }}
          />
          {selected ? <Folders mailbox={selected} /> : null}
        </>
      )}
    </SectionCard>
  )
}

function Folders({ mailbox }: { mailbox: MailboxDiff }) {
  const t = useMessages(preflightMessages).sync
  const side = (n: FolderNumbers | null) =>
    n ? (
      <span className="text-sm whitespace-nowrap tabular-nums">
        {t.messages(n.messages)}
      </span>
    ) : (
      <MutedCell>{t.missing}</MutedCell>
    )
  const columns: DataViewColumn<FolderStatus>[] = [
    {
      id: "name",
      header: t.folderColumns.name,
      width: "minmax(8rem,2fr)",
      hideable: false,
      sortValue: (f) => f.name,
      cell: (f) => <PrimaryCell icon={FolderIcon} title={f.name} />,
    },
    {
      id: "source",
      header: t.folderColumns.source,
      width: "max-content",
      align: "right",
      sortValue: (f) => f.source?.messages,
      cell: (f) => side(f.source),
    },
    {
      id: "here",
      header: t.folderColumns.here,
      width: "max-content",
      align: "right",
      sortValue: (f) => f.here?.messages,
      cell: (f) => side(f.here),
    },
    {
      id: "uidvalidity",
      header: t.folderColumns.uidvalidity,
      width: "max-content",
      hideBelow: "sm",
      cell: (f) =>
        f.source && f.here ? (
          <Badge
            size="sm"
            variant={
              f.source.uidvalidity === f.here.uidvalidity
                ? "secondary"
                : "warning"
            }
          >
            {f.source.uidvalidity === f.here.uidvalidity ? t.same : t.differs}
          </Badge>
        ) : (
          <MutedCell>—</MutedCell>
        ),
    },
  ]
  return (
    <div className="flex flex-col gap-2 rounded-xl border border-gray-alpha-150 p-3">
      <p className="text-sm font-medium">{t.folders(mailbox.address)}</p>
      <DataView
        id="preflight-folders"
        urlPrefix="pff"
        rows={mailbox.folders}
        columns={columns}
        getRowId={(f) => f.name}
        defaultSort={{ id: "name", desc: false }}
        toolbar={false}
        pageSize={0}
        empty={{ icon: <FolderIcon />, title: t.noFolders }}
      />
    </div>
  )
}
