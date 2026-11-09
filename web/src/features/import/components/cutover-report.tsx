import {
  CircleAlertIcon,
  DatabaseIcon,
  GlobeIcon,
  MailIcon,
  MailWarningIcon,
  NetworkIcon,
} from "lucide-react"
import type { ReactNode } from "react"
import { Link } from "react-router"

import { Callout } from "@/components/shared/callout"
import { Button } from "@/components/ui/button"

import { SectionCard } from "@/components/shared/section-card"
import { CopyButton } from "@/components/shared/copy-button"
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert"
import { Badge } from "@/components/ui/badge"
import {
  DataView,
  MutedCell,
  PrimaryCell,
  type DataViewColumn,
} from "@/components/shared/data-view"
import { useLocalizedPath, useMessages } from "@/i18n"

import { importMessages } from "../messages"
import type { Report } from "../types"

function Bullets({
  items,
  ordered = false,
}: {
  items: string[]
  ordered?: boolean
}) {
  const List = ordered ? "ol" : "ul"
  return (
    <List
      className={`m-0 space-y-1.5 pl-5 text-sm marker:text-subtle ${ordered ? "list-decimal" : "list-disc"}`}
    >
      {items.map((item, i) => (
        <li key={i} className="break-words">
          {item}
        </li>
      ))}
    </List>
  )
}

/** One short read-only list of the report: no toolbar, everything on one page. */
function ReportList<T>({
  id,
  rows,
  columns,
  icon,
}: {
  id: string
  rows: T[]
  columns: DataViewColumn<T>[]
  icon: ReactNode
}) {
  const t = useMessages(importMessages).report
  return (
    <DataView
      id={id}
      urlPrefix={id}
      rows={rows}
      columns={columns}
      toolbar={false}
      pageSize={0}
      getRowId={(row) => rows.indexOf(row)}
      empty={{ icon, title: t.empty.title, description: t.empty.description }}
    />
  )
}

/** "Cutover checklist" of a finished run. */
export function CutoverReport({ report }: { report: Report }) {
  const t = useMessages(importMessages).report
  const localize = useLocalizedPath()
  const dnsColumns: DataViewColumn<Report["dns"][number]>[] = [
    {
      id: "name",
      header: t.dnsColumns.name,
      width: "minmax(12rem,2fr)",
      hideable: false,
      cell: (r) => <PrimaryCell icon={NetworkIcon} title={r.name} />,
    },
    {
      id: "type",
      header: t.dnsColumns.type,
      width: "max-content",
      cell: (r) => (
        <Badge size="sm" variant="secondary">
          {r.type}
        </Badge>
      ),
    },
    {
      id: "value",
      header: t.dnsColumns.value,
      width: "minmax(12rem,2fr)",
      cell: (r) => <MutedCell code>{r.value}</MutedCell>,
    },
    {
      id: "purpose",
      header: t.dnsColumns.purpose,
      width: "minmax(8rem,1fr)",
      hideBelow: "md",
      cell: (r) => (
        <span className="flex min-w-0 items-center gap-2">
          <MutedCell>{r.purpose}</MutedCell>
          {r.optional ? (
            <Badge size="sm" variant="outline">
              {t.optional}
            </Badge>
          ) : null}
        </span>
      ),
    },
  ]
  const mailColumns: DataViewColumn<Report["mail_clients"][number]>[] = [
    {
      id: "domain",
      header: t.mailColumns.domain,
      width: "minmax(12rem,2fr)",
      hideable: false,
      cell: (m) => (
        <PrimaryCell icon={MailIcon} title={m.domain} subtitle={t.ports(m)} />
      ),
    },
    {
      id: "host",
      header: t.mailColumns.host,
      width: "minmax(8rem,1fr)",
      hideBelow: "md",
      cell: (m) => <MutedCell mono>{m.host || "—"}</MutedCell>,
    },
    {
      id: "username",
      header: t.mailColumns.username,
      width: "minmax(8rem,1fr)",
      cell: (m) => <MutedCell mono>{m.username}</MutedCell>,
    },
  ]
  const databaseColumns: DataViewColumn<Report["databases"][number]>[] = [
    {
      id: "name",
      header: t.databaseColumns.name,
      width: "minmax(12rem,2fr)",
      hideable: false,
      cell: (d) => (
        <PrimaryCell icon={DatabaseIcon} title={d.name} subtitle={d.source} />
      ),
    },
    {
      id: "source",
      header: t.databaseColumns.source,
      width: "minmax(8rem,1fr)",
      hideBelow: "lg",
      defaultHidden: true,
      cell: (d) => <MutedCell mono>{d.source}</MutedCell>,
    },
    {
      id: "user",
      header: t.databaseColumns.user,
      width: "minmax(8rem,1fr)",
      hideBelow: "sm",
      cell: (d) => <MutedCell mono>{d.user}</MutedCell>,
    },
    {
      id: "host",
      header: t.databaseColumns.host,
      width: "minmax(8rem,1fr)",
      hideBelow: "md",
      cell: (d) => <MutedCell mono>{d.host}</MutedCell>,
    },
  ]
  const names = report.hosts_names ?? []
  const others = (report.hosts_addresses ?? []).filter(
    (a) => a.scope !== "public"
  )

  return (
    <div className="flex flex-col gap-8">
      <div>
        <h2 className="text-lg font-medium text-foreground">{t.title}</h2>
        <p className="text-sm text-secondary">{t.description}</p>
      </div>

      {report.problems.length > 0 ? (
        <Alert variant="destructive">
          <CircleAlertIcon />
          <AlertTitle>{t.problems}</AlertTitle>
          <AlertDescription>
            <p>{t.problemsLead}</p>
            <Bullets items={report.problems} />
          </AlertDescription>
        </Alert>
      ) : null}

      {report.hosts_line ? (
        <SectionCard title={t.hosts} description={t.hostsHint} as="div">
          <div className="flex items-center gap-2 px-4 py-3">
            <code className="min-w-0 flex-1 font-mono text-xs break-all">
              {report.hosts_line}
            </code>
            <CopyButton
              value={report.hosts_line}
              label={t.copy}
              copiedLabel={t.copied}
              size="icon-xs"
              variant="outline"
            />
          </div>
          {others.length > 0 && names.length > 0 ? (
            <div className="flex flex-col gap-2 border-t border-gray-alpha-150 px-4 py-3">
              <p className="text-sm text-secondary">{t.hostsAddresses}</p>
              <ul className="flex flex-col gap-1.5">
                {others.map((a) => {
                  const line = `${a.address} ${names.join(" ")}`
                  return (
                    <li key={a.address} className="flex items-center gap-2">
                      <Badge size="sm" variant="outline">
                        {t.scopes[a.scope] ?? a.scope}
                        {a.interface ? ` · ${a.interface}` : ""}
                      </Badge>
                      <code className="min-w-0 flex-1 font-mono text-xs break-all">
                        {line}
                      </code>
                      <CopyButton
                        value={line}
                        label={t.copy}
                        copiedLabel={t.copied}
                        size="icon-xs"
                        variant="outline"
                      />
                    </li>
                  )
                })}
              </ul>
            </div>
          ) : null}
        </SectionCard>
      ) : null}

      {report.public_ip_missing ? (
        <Callout
          icon={GlobeIcon}
          variant="caution"
          lead={t.publicMissingLead}
          action={
            <Button asChild variant="outline" size="sm">
              <Link to={localize("/settings/general")}>{t.openSettings}</Link>
            </Button>
          }
        >
          {t.publicMissing}
        </Callout>
      ) : null}

      {report.mail_hostname_missing ? (
        <Callout
          icon={MailWarningIcon}
          variant="caution"
          lead={t.mailHostnameMissingLead}
          action={
            <Button asChild variant="outline" size="sm">
              <Link to={localize("/settings/mail")}>{t.openSettings}</Link>
            </Button>
          }
        >
          {t.mailHostnameMissing}
        </Callout>
      ) : null}

      {report.dns.length > 0 ? (
        <SectionCard title={t.dns} variant="bare" as="div">
          <ReportList
            id="report-dns"
            rows={report.dns}
            columns={dnsColumns}
            icon={<NetworkIcon />}
          />
        </SectionCard>
      ) : null}

      {report.mail_clients.length > 0 ? (
        <SectionCard title={t.mail} variant="bare" as="div">
          <ReportList
            id="report-mail"
            rows={report.mail_clients}
            columns={mailColumns}
            icon={<MailIcon />}
          />
        </SectionCard>
      ) : null}

      {report.databases.length > 0 ? (
        <SectionCard
          title={t.databases}
          description={t.databasesHint}
          variant="bare"
          as="div"
        >
          <ReportList
            id="report-databases"
            rows={report.databases}
            columns={databaseColumns}
            icon={<DatabaseIcon />}
          />
        </SectionCard>
      ) : null}

      {report.rewrites.length > 0 ? (
        <SectionCard title={t.rewrites} variant="bare" as="div">
          <Bullets items={report.rewrites} />
        </SectionCard>
      ) : null}

      {report.not_migrated.length > 0 ? (
        <SectionCard title={t.notMigrated} variant="bare" as="div">
          <Bullets items={report.not_migrated} />
        </SectionCard>
      ) : null}

      {report.next_steps.length > 0 ? (
        <SectionCard title={t.nextSteps} variant="bare" as="div">
          <Bullets items={report.next_steps} ordered />
        </SectionCard>
      ) : null}
    </div>
  )
}
