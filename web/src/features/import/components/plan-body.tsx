import { CircleAlertIcon, TriangleAlertIcon } from "lucide-react"

import { SectionHeader } from "@/components/shared/section-card"
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert"
import { Badge } from "@/components/ui/badge"
import { INTL_LOCALES, useLocale, useMessages } from "@/i18n"
import { useFormatters } from "@/lib/use-formatters"

import { formatBytes } from "../lib/format"
import { importMessages } from "../messages"
import type { ImportPlan, PlanItem } from "../types"

const ACTION_VARIANT = {
  create: "success",
  copy: "info",
  set: "secondary",
  rewrite: "purple",
  skip: "default",
} as const

function Section({
  title,
  hint,
  children,
}: {
  title: string
  hint?: string
  children: React.ReactNode
}) {
  return (
    <section className="flex flex-col gap-2">
      <SectionHeader title={title} description={hint} as="h3" />
      {children}
    </section>
  )
}

function Rows({ rows }: { rows: [string, React.ReactNode][] }) {
  return (
    <dl className="m-0 divide-y divide-gray-alpha-150 rounded-xl border border-gray-alpha-150">
      {rows.map(([label, value]) => (
        <div
          key={label}
          className="flex items-center gap-4 px-4 py-2.5 text-sm"
        >
          <dt className="w-36 shrink-0 text-secondary">{label}</dt>
          <dd className="m-0 min-w-0 flex-1 break-words text-foreground">
            {value}
          </dd>
        </div>
      ))}
    </dl>
  )
}

function Bullets({ items }: { items: string[] }) {
  return (
    <ul className="m-0 list-disc space-y-1 pl-5 text-sm marker:text-subtle">
      {items.map((item) => (
        <li key={item}>{item}</li>
      ))}
    </ul>
  )
}

/** Everything a plan says; the peek and the start dialog show it. */
export function PlanBody({ plan }: { plan: ImportPlan }) {
  const t = useMessages(importMessages).plan
  const locale = INTL_LOCALES[useLocale()]
  const { formatMegabytes, formatDay } = useFormatters()
  const number = new Intl.NumberFormat(locale)
  const limit = (n: number) => (n > 0 ? number.format(n) : t.unlimited)
  const mb = (n: number) => (n > 0 ? formatMegabytes(n) : t.unlimited)

  const groups = new Map<string, PlanItem[]>()
  for (const item of plan.items) {
    groups.set(item.step, [...(groups.get(item.step) ?? []), item])
  }
  const steps = useMessages(importMessages).steps
  // Admin-owned on the source: imported without a customer.
  const platform = plan.customer.action === "platform"

  return (
    <>
      {plan.conflicts.length > 0 ? (
        <Alert variant="destructive">
          <CircleAlertIcon />
          <AlertTitle>{t.conflicts}</AlertTitle>
          <AlertDescription>
            <p>{t.conflictsLead}</p>
            <Bullets items={plan.conflicts} />
          </AlertDescription>
        </Alert>
      ) : null}
      {plan.warnings.length > 0 ? (
        <Alert variant="warning">
          <TriangleAlertIcon />
          <AlertTitle>{t.warnings}</AlertTitle>
          <AlertDescription className="text-amber-900">
            <Bullets items={plan.warnings} />
          </AlertDescription>
        </Alert>
      ) : null}
      {plan.resume_subscription ? (
        <p className="text-sm text-secondary">
          {t.resume(plan.resume_subscription)}
        </p>
      ) : null}

      <Section title={t.customer}>
        <Rows
          rows={[
            [
              t.customer,
              <span key="c" className="flex flex-wrap items-center gap-2">
                {platform ? (
                  <Badge size="sm" variant="outline" title={t.platformHint}>
                    {t.platform}
                  </Badge>
                ) : (
                  <>
                    {plan.customer.name}
                    <Badge
                      size="sm"
                      variant={
                        plan.customer.action === "create"
                          ? "success"
                          : "secondary"
                      }
                    >
                      {plan.customer.action === "create" ? t.create : t.use}
                    </Badge>
                  </>
                )}
              </span>,
            ],
            ...(platform
              ? []
              : ([[t.email, plan.customer.email]] as [
                  string,
                  React.ReactNode,
                ][])),
            [t.sourceLogin, <span key="l">{plan.customer.source_login}</span>],
          ]}
        />
        {plan.customer.reason ? (
          <p className="text-sm text-secondary">{plan.customer.reason}</p>
        ) : null}
      </Section>

      <Section title={t.plan}>
        <Rows
          rows={[
            [
              t.plan,
              <span key="p" className="flex flex-wrap items-center gap-2">
                {plan.plan.name}
                <Badge
                  size="sm"
                  variant={
                    plan.plan.action === "create" ? "success" : "secondary"
                  }
                >
                  {plan.plan.action === "create" ? t.create : t.use}
                </Badge>
              </span>,
            ],
            [t.diskLimit, mb(plan.plan.disk_mb)],
            [t.trafficLimit, mb(plan.plan.traffic_mb)],
            [t.domainsLimit, limit(plan.plan.max_domains)],
            [t.databasesLimit, limit(plan.plan.max_databases)],
            [t.mailboxesLimit, limit(plan.plan.max_mailboxes)],
            [t.php, plan.php_version ?? plan.plan.php_version ?? "–"],
            ...(plan.ends_at
              ? ([[t.endsAt, formatDay(plan.ends_at.slice(0, 10))]] as [
                  string,
                  React.ReactNode,
                ][])
              : []),
          ]}
        />
      </Section>

      <Section title={t.totals}>
        <Rows
          rows={[
            [t.totalDomains, number.format(plan.totals.domains)],
            [t.totalFiles, formatBytes(plan.totals.files_bytes, locale)],
            [
              t.totalDatabases,
              `${number.format(plan.totals.databases)} (${formatBytes(plan.totals.databases_bytes, locale)})`,
            ],
            [
              t.totalMail,
              `${number.format(plan.totals.mailboxes)} ${t.totalMailboxes.toLowerCase()} (${formatBytes(plan.totals.mail_bytes, locale)})`,
            ],
            [t.totalCron, number.format(plan.totals.cron_jobs)],
          ]}
        />
      </Section>

      <Section title={t.items}>
        <div className="flex flex-col gap-4">
          {[...groups.entries()].map(([step, items]) => (
            <div key={step} className="flex flex-col gap-1.5">
              <h4 className="text-xs font-normal text-secondary">
                {steps[step] ?? step}
              </h4>
              <ul className="m-0 list-none divide-y divide-gray-alpha-150 rounded-xl border border-gray-alpha-150 p-0">
                {items.map((item, i) => (
                  <li
                    key={i}
                    className="flex items-start gap-3 px-4 py-2.5 text-sm"
                  >
                    <Badge
                      size="sm"
                      variant={ACTION_VARIANT[item.action]}
                      className="mt-0.5 min-w-16 justify-center"
                    >
                      {t.itemActions[item.action] ?? item.action}
                    </Badge>
                    <div className="min-w-0 flex-1">
                      <p className="text-foreground">{item.label}</p>
                      {item.detail ? (
                        <p className="text-xs break-words text-secondary">
                          {item.detail}
                        </p>
                      ) : null}
                      {item.quota_source ? (
                        <p className="text-xs text-secondary">
                          {t.quotaFrom(
                            mb(item.quota_mb ?? 0),
                            t.quotaSources[item.quota_source] ??
                              item.quota_source
                          )}
                        </p>
                      ) : null}
                    </div>
                  </li>
                ))}
              </ul>
            </div>
          ))}
        </div>
      </Section>

      {plan.unsupported.length > 0 ? (
        <Section title={t.notMigrated} hint={t.notMigratedHint}>
          <Bullets items={plan.unsupported} />
        </Section>
      ) : null}
    </>
  )
}
