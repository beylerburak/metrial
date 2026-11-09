import { ArrowRightToLineIcon, GlobeIcon, Undo2Icon, XIcon } from "lucide-react"
import { useState } from "react"

import { CopyButton } from "@/components/shared/copy-button"
import { IconTile } from "@/components/shared/icon-tile"
import { QueryBoundary } from "@/components/shared/query-boundary"
import { SectionCard } from "@/components/shared/section-card"
import { Alert, AlertDescription } from "@/components/ui/alert"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import {
  Sheet,
  SheetClose,
  SheetContent,
  SheetDescription,
  SheetTitle,
} from "@/components/ui/sheet"
import { commonMessages, useMessages } from "@/i18n"
import { useFormatters } from "@/lib/use-formatters"

import { useRemoteDomain } from "../../hooks/use-migration"
import { migrationMessages } from "../../migration-messages"
import type { MailRecord, RemoteDomain } from "../../migration-types"
import { CutoverDialog, RollbackDialog } from "./cutover-dialogs"
import { cutoverBlock } from "./remote-section"
import { StateBadge } from "./state-badge"

/** Right-side panel: state, progress, copy report and (after the cutover) the DNS records to change. */
export function RemoteDomainPeek({
  id,
  onClose,
}: {
  id: number | null
  onClose: () => void
}) {
  const t = useMessages(migrationMessages).remote.detail
  const common = useMessages(commonMessages)
  const query = useRemoteDomain(id)
  const [action, setAction] = useState<"cutover" | "rollback" | null>(null)
  const domain = query.data

  return (
    <Sheet open={id !== null} onOpenChange={(next) => !next && onClose()}>
      <SheetContent
        side="right"
        showCloseButton={false}
        className="gap-0 border-gray-alpha-150 bg-background p-0 shadow-lg data-[side=right]:w-full data-[side=right]:sm:max-w-[37.5rem]"
      >
        <div className="flex items-center gap-3 px-6 pt-6">
          <IconTile size="sm">
            <GlobeIcon />
          </IconTile>
          <div className="flex min-w-0 flex-col">
            <SheetTitle className="truncate text-lg leading-[1.625rem] font-medium tracking-[-0.045px]">
              {domain?.name ?? ""}
            </SheetTitle>
            <SheetDescription className="text-sm text-secondary">
              {t.stateTitle}
            </SheetDescription>
          </div>
          <SheetClose
            className="absolute top-5 right-5 rounded-xs opacity-70 outline-ring transition-opacity hover:opacity-100 kbd:focus-visible:ring-2 [&_svg]:size-[1.125rem]"
            aria-label={common.close}
          >
            <XIcon />
          </SheetClose>
        </div>
        <div className="flex min-h-0 flex-1 flex-col gap-8 overflow-y-auto px-6 pt-8 pb-6">
          <QueryBoundary query={query} skeleton="section">
            {(d) => (
              <>
                <Status domain={d} onAction={setAction} />
                {d.last_sync_report.length > 0 ? <Report domain={d} /> : null}
                {d.dns && d.dns.length > 0 ? (
                  <DnsRecords records={d.dns} />
                ) : null}
              </>
            )}
          </QueryBoundary>
        </div>
        <CutoverDialog
          target={action === "cutover" && domain ? domain : null}
          onClose={() => setAction(null)}
        />
        <RollbackDialog
          target={action === "rollback" && domain ? domain : null}
          onClose={() => setAction(null)}
        />
      </SheetContent>
    </Sheet>
  )
}

function Status({
  domain: d,
  onAction,
}: {
  domain: RemoteDomain
  onAction: (a: "cutover" | "rollback") => void
}) {
  const m = useMessages(migrationMessages).remote
  const t = m.detail
  const { formatDateTime } = useFormatters()
  const block = cutoverBlock(d)
  const row = (label: string, value: React.ReactNode) => (
    <div className="flex items-center justify-between gap-4 px-4 py-3 text-sm">
      <dt className="text-secondary">{label}</dt>
      <dd className="m-0 text-right">{value}</dd>
    </div>
  )
  return (
    <div className="flex flex-col gap-4">
      {d.progress ? (
        <Alert>
          <AlertDescription>
            {m.progress}: {d.progress}
          </AlertDescription>
        </Alert>
      ) : null}
      {d.last_sync_error ? (
        <Alert variant="destructive">
          <AlertDescription>
            {t.error}: {d.last_sync_error}
          </AlertDescription>
        </Alert>
      ) : null}
      <SectionCard title={t.stateTitle} as="dl">
        {row(t.state, <StateBadge state={d.state} />)}
        {row(t.source, d.source)}
        {row(t.mailboxes, <span className="tabular-nums">{d.mailboxes}</span>)}
        {row(
          t.lastSync,
          d.last_sync_at ? formatDateTime(d.last_sync_at) : t.never
        )}
        {d.cutover_at ? row(t.cutoverAt, formatDateTime(d.cutover_at)) : null}
      </SectionCard>
      {d.state === "remote" ? (
        <div className="flex items-center gap-3">
          <Button disabled={block !== null} onClick={() => onAction("cutover")}>
            <ArrowRightToLineIcon />
            {m.cutover}
          </Button>
          {block ? (
            <span className="text-[13px] text-secondary">{m[block]}</span>
          ) : null}
        </div>
      ) : null}
      {d.state === "local" ? (
        <div>
          <Button variant="outline" onClick={() => onAction("rollback")}>
            <Undo2Icon />
            {m.rollback}
          </Button>
        </div>
      ) : null}
    </div>
  )
}

function Report({ domain }: { domain: RemoteDomain }) {
  const t = useMessages(migrationMessages).remote.detail
  return (
    <SectionCard title={t.report} as="ul">
      {domain.last_sync_report.map((r) => (
        <li
          key={r.address}
          className="flex items-start justify-between gap-3 px-4 py-2.5 text-sm"
        >
          <span className="min-w-0">
            <span className="block truncate font-medium">{r.address}</span>
            {r.error ? (
              <span className="block text-[13px] leading-[18px] text-error">
                {r.error}
              </span>
            ) : null}
          </span>
          <Badge size="sm" variant={r.ok ? "success" : "destructive"}>
            {r.ok ? t.reportOk : t.reportFailed}
          </Badge>
        </li>
      ))}
    </SectionCard>
  )
}

function DnsRecords({ records }: { records: MailRecord[] }) {
  const t = useMessages(migrationMessages).remote.detail
  return (
    <SectionCard title={t.dnsTitle} description={t.dnsDescription} as="ul">
      {records.map((r) => (
        <li
          key={`${r.name}-${r.type}-${r.value}`}
          className="flex flex-col gap-2 px-4 py-3 text-sm"
        >
          <span className="flex items-center gap-2 font-medium uppercase">
            <Badge variant="outline" size="sm">
              {r.type}
            </Badge>
            {r.purpose}
          </span>
          <CopyLine label={t.dnsName} value={r.name} />
          <CopyLine label={t.dnsValue} value={r.value} />
        </li>
      ))}
    </SectionCard>
  )
}

function CopyLine({ label, value }: { label: string; value: string }) {
  const t = useMessages(migrationMessages).remote.detail
  return (
    <div className="flex flex-col gap-1">
      <span className="text-xs text-secondary uppercase">{label}</span>
      <div className="flex min-w-0 items-start justify-between gap-2 rounded-[10px] bg-gray-alpha-50 py-1.5 pr-1.5 pl-3">
        <span className="min-w-0 py-1 font-mono text-xs leading-5 break-all">
          {value}
        </span>
        <CopyButton
          value={value}
          label={t.copy}
          copiedLabel={t.copied}
          size="icon-xs"
        />
      </div>
    </div>
  )
}
