import { CloudIcon, EyeOffIcon, NetworkIcon, RefreshCwIcon } from "lucide-react"

import {
  DataView,
  MutedCell,
  PrimaryCell,
  type DataViewColumn,
} from "@/components/shared/data-view"
import { QueryBoundary } from "@/components/shared/query-boundary"
import { SectionCard } from "@/components/shared/section-card"
import { Callout } from "@/components/shared/callout"
import { Alert, AlertDescription } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import { Spinner } from "@/components/ui/spinner"
import { useMessages } from "@/i18n"

import { useDomainDns } from "../hooks/use-domain-dns"
import { domainsMessages } from "../messages"
import type { DnsCheck, Domain } from "../types"
import { DnsStatusBadge } from "./badges"
import { DomainPeek } from "./domain-peek"

type DnsPeekProps = {
  domain: Domain
  open: boolean
  onOpenChange: (open: boolean) => void
}

/** Records to set and the live comparison for one domain. */
export function DnsPeek({ domain, open, onOpenChange }: DnsPeekProps) {
  const t = useMessages(domainsMessages)
  const dns = useDomainDns(domain.id)

  return (
    <DomainPeek
      open={open}
      onOpenChange={onOpenChange}
      icon={NetworkIcon}
      title={domain.name}
      description={t.dns.description}
    >
      {domain.tailnet_only ? (
        <Callout icon={EyeOffIcon} lead={t.privacy.dnsLead}>
          {t.privacy.dnsNote}
        </Callout>
      ) : null}
      <QueryBoundary query={dns}>
        {(check) => (
          <>
            {check.behind_cloudflare ? (
              <Callout icon={CloudIcon} lead={t.dns.cloudflareNote} />
            ) : null}
            <SectionCard
              title={t.dns.title}
              as="ul"
              actions={
                <>
                  <DnsStatusBadge status={check.status} />
                  <Button
                    variant="outline"
                    size="sm"
                    disabled={dns.isFetching}
                    onClick={() => void dns.refetch()}
                  >
                    {dns.isFetching ? <Spinner /> : <RefreshCwIcon />}
                    {t.dns.recheck}
                  </Button>
                </>
              }
            >
              <li>
                <Records check={check} isPrivate={domain.tailnet_only} />
              </li>
            </SectionCard>
          </>
        )}
      </QueryBoundary>
    </DomainPeek>
  )
}

function Records({
  check,
  isPrivate,
}: {
  check: DnsCheck
  isPrivate: boolean
}) {
  const t = useMessages(domainsMessages)

  const columns: DataViewColumn<DnsCheck["records"][number]>[] = [
    {
      id: "name",
      header: t.dns.name,
      width: "minmax(8rem,1fr)",
      hideable: false,
      cell: (r) => (
        <PrimaryCell title={<span>{r.name}</span>} subtitle={r.type} />
      ),
    },
    {
      id: "value",
      header: t.dns.value,
      width: "minmax(8rem,1.5fr)",
      cell: (r) => (
        <div className="flex min-w-0 flex-col leading-[18px]">
          <MutedCell code className="text-foreground">
            {r.value}
          </MutedCell>
          <MutedCell code className="text-xs">
            {r.found.length ? r.found.join(", ") : "—"}
          </MutedCell>
        </div>
      ),
    },
    {
      id: "status",
      header: t.dns.status,
      width: "max-content",
      cell: (r) => <DnsStatusBadge status={r.status} />,
    },
  ]

  if (check.records.length === 0) {
    return (
      <div className="flex flex-col gap-3 p-4">
        <Alert>
          <AlertDescription>
            {isPrivate ? t.privacy.noAddress : t.dns.noPublicIp}
          </AlertDescription>
        </Alert>
        <ul className="flex flex-col gap-1 text-sm">
          {check.lookups.map((l) => (
            <li key={l.name} className="flex gap-2">
              <span>{l.name}</span>
              <span className="text-secondary">
                {l.addresses.length
                  ? l.addresses.join(", ")
                  : t.dns.nothingFound}
              </span>
            </li>
          ))}
        </ul>
      </div>
    )
  }

  return (
    <DataView
      id="domain-dns-records"
      urlPrefix="dns"
      rows={check.records}
      columns={columns}
      getRowId={(r) => `${r.name}-${r.type}`}
      rowLabel={(r) => r.name}
      toolbar={false}
      pageSize={0}
      empty={{ icon: <NetworkIcon />, title: t.dns.nothingFound }}
    />
  )
}
