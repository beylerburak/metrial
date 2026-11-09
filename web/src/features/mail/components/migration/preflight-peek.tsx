import {
  ClipboardCheckIcon,
  RefreshCwIcon,
  TriangleAlertIcon,
} from "lucide-react"

import { Callout } from "@/components/shared/callout"
import { DetailPeek } from "@/components/shared/detail-peek"
import { QueryError } from "@/components/shared/query-error"
import { SectionCard } from "@/components/shared/section-card"
import { SummaryStrip } from "@/components/shared/summary-strip"
import { Button } from "@/components/ui/button"
import { Spinner } from "@/components/ui/spinner"
import { useMessages } from "@/i18n"

import { usePreflight } from "../../hooks/use-relays"
import { useFormatBytes } from "../../lib/use-format-bytes"
import type { Preflight, RemoteDomain } from "../../migration-types"
import { preflightMessages } from "../../preflight-messages"
import {
  DnsTable,
  ProtocolsTable,
  RelayRulesTable,
  SyncTable,
} from "./preflight-tables"

/** Right side panel: the pre-flight report of one remote domain (fetched when opened). */
export function PreflightPeek({
  domain,
  onClose,
}: {
  domain: RemoteDomain | null
  onClose: () => void
}) {
  const t = useMessages(preflightMessages)
  const query = usePreflight(domain?.id ?? null)
  return (
    <DetailPeek
      open={domain !== null}
      onOpenChange={(next) => !next && onClose()}
      icon={ClipboardCheckIcon}
      title={t.title(domain?.name ?? "")}
      description={t.description}
      actions={
        <Button
          variant="outline"
          size="sm"
          disabled={query.isFetching}
          onClick={() => void query.refetch()}
        >
          {query.isFetching ? <Spinner /> : <RefreshCwIcon />}
          {t.refresh}
        </Button>
      }
    >
      {query.isPending || (query.isFetching && !query.isSuccess) ? (
        <div className="flex items-center gap-3 rounded-xl bg-gray-alpha-50 p-4 text-sm text-secondary">
          <Spinner />
          {t.loading}
        </div>
      ) : query.isError ? (
        <QueryError
          error={query.error}
          onRetry={() => void query.refetch()}
          retrying={query.isFetching}
        />
      ) : (
        <Report report={query.data} />
      )}
    </DetailPeek>
  )
}

function Report({ report: p }: { report: Preflight }) {
  return (
    <div className="flex flex-col gap-8">
      {p.warnings.length > 0 ? (
        <div className="flex flex-col gap-2" role="list">
          {p.warnings.map((w) => (
            <div role="listitem" key={w}>
              <Callout icon={TriangleAlertIcon} variant="warning" lead={w} />
            </div>
          ))}
        </div>
      ) : null}
      <Mailboxes report={p} />
      <ProtocolsTable protocols={p.protocols} />
      <RelayRulesTable rules={p.source_relays} here={p.relays_here} />
      <DnsTable changes={p.dns} />
      <SyncTable mailboxes={p.sync} />
    </div>
  )
}

function Mailboxes({ report: p }: { report: Preflight }) {
  const t = useMessages(preflightMessages).mailboxes
  const formatBytes = useFormatBytes()
  const m = p.mailboxes
  const num = (n: number) => <span className="tabular-nums">{n}</span>
  return (
    <SectionCard title={t.title} as="div" variant="bare">
      <SummaryStrip
        items={[
          { label: t.here, value: num(m.here) },
          { label: t.plesk, value: num(m.plesk_layout) },
          { label: t.legacy, value: num(m.legacy_ready) },
          {
            label: t.source,
            value:
              m.source === null ? (
                <span className="text-secondary">{t.unknown}</span>
              ) : (
                <span className="tabular-nums">
                  {t.sourceValue(m.source, formatBytes(m.source_bytes ?? 0))}
                </span>
              ),
          },
          {
            label: t.method,
            value: t.methods[p.sync_method] ?? p.sync_method,
          },
          {
            label: t.legacyOffered,
            value: p.legacy_auth_offered ? t.yes : t.no,
          },
        ]}
      />
    </SectionCard>
  )
}
