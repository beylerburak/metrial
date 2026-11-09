import {
  CircleAlertIcon,
  PackageIcon,
  TriangleAlertIcon,
  XIcon,
} from "lucide-react"
import { useState } from "react"
import { useNavigate } from "react-router"

import { IconTile } from "@/components/shared/icon-tile"
import { SectionHeader } from "@/components/shared/section-card"
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import {
  Sheet,
  SheetClose,
  SheetContent,
  SheetDescription,
  SheetTitle,
} from "@/components/ui/sheet"
import { Skeleton } from "@/components/ui/skeleton"
import { Spinner } from "@/components/ui/spinner"
import {
  commonMessages,
  INTL_LOCALES,
  useLocale,
  useLocalizedPath,
  useMessages,
} from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"
import { useFormatters } from "@/lib/use-formatters"

import { usePlan } from "../hooks/use-import"
import { formatBytes } from "../lib/format"
import { importMessages } from "../messages"
import type { ImportPlan, PlanItem } from "../types"
import {
  DEFAULT_TOGGLES,
  OptionsToggles,
  type Toggles,
} from "./options-toggles"
import { useStartImport } from "./start-import-dialog"

const ACTION_VARIANT = {
  create: "success",
  copy: "info",
  set: "secondary",
  rewrite: "purple",
  skip: "default",
} as const

export function PlanPeek({
  sourceId,
  keyName,
  onClose,
}: {
  sourceId: number
  /** Main domain of the subscription; null = closed. */
  keyName: string | null
  onClose: () => void
}) {
  return keyName ? (
    <PlanPeekBody
      key={keyName}
      sourceId={sourceId}
      keyName={keyName}
      onClose={onClose}
    />
  ) : null
}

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

function PlanPeekBody({
  sourceId,
  keyName,
  onClose,
}: {
  sourceId: number
  keyName: string
  onClose: () => void
}) {
  const t = useMessages(importMessages)
  const p = t.plan
  const common = useMessages(commonMessages)
  const errorMessage = useErrorMessage()
  const navigate = useNavigate()
  const localize = useLocalizedPath()
  const [toggles, setToggles] = useState<Toggles>(DEFAULT_TOGGLES)
  const query = usePlan(sourceId, keyName, toggles)
  const { run, isPending } = useStartImport(sourceId)
  const plan = query.data
  const ready = !!plan && plan.ready && !query.isFetching

  function start() {
    run([keyName], toggles, (started) => {
      onClose()
      const id = started[0]?.run?.id
      if (id) void navigate(localize(`/settings/import/runs/${id}`))
    })
  }

  return (
    <Sheet open onOpenChange={(next) => !next && onClose()}>
      <SheetContent
        side="right"
        showCloseButton={false}
        className="gap-0 p-0 data-[side=right]:w-full data-[side=right]:sm:max-w-[37.5rem]"
      >
        <div className="flex items-center px-6 pt-6 pr-14">
          <SheetTitle className="flex min-w-0 items-center gap-2 text-lg font-medium text-foreground">
            <IconTile
              size="sm"
              className="size-11 shrink-0 border-border shadow-none"
            >
              <PackageIcon />
            </IconTile>
            <span className="truncate">{p.title(keyName)}</span>
            {query.isFetching && plan ? <Spinner className="shrink-0" /> : null}
          </SheetTitle>
          <SheetDescription className="sr-only">
            {p.description}
          </SheetDescription>
          <SheetClose
            className="absolute top-5 right-5 rounded-xs opacity-70 focus-ring transition-opacity hover:opacity-100 [&_svg]:size-5 [&_svg]:stroke-[1.5]"
            aria-label={common.close}
          >
            <XIcon />
          </SheetClose>
        </div>

        <div className="flex min-h-0 flex-1 flex-col gap-6 overflow-y-auto px-7 pt-4 pb-6">
          <p className="text-sm text-secondary">{p.description}</p>
          <Section title={p.options}>
            <OptionsToggles value={toggles} onChange={setToggles} withHints />
          </Section>

          {query.isPending ? (
            <div
              className="flex flex-col gap-3"
              role="status"
              aria-label={p.loading}
            >
              <p className="flex items-center gap-2 text-sm text-secondary">
                <Spinner />
                {p.loading}
              </p>
              <Skeleton className="h-24 w-full rounded-xl" />
              <Skeleton className="h-24 w-full rounded-xl" />
              <Skeleton className="h-32 w-full rounded-xl" />
            </div>
          ) : query.isError ? (
            <Alert variant="destructive">
              <CircleAlertIcon />
              <AlertTitle>{p.failed}</AlertTitle>
              <AlertDescription>
                {errorMessage(query.error)}
                <div className="mt-2">
                  <Button
                    variant="outline"
                    size="sm"
                    onClick={() => void query.refetch()}
                  >
                    {p.retry}
                  </Button>
                </div>
              </AlertDescription>
            </Alert>
          ) : plan ? (
            <PlanBody plan={plan} />
          ) : null}
        </div>

        <div className="flex justify-end gap-2 border-t p-4">
          <SheetClose asChild>
            <Button type="button" variant="outline">
              {p.close}
            </Button>
          </SheetClose>
          <Button disabled={!ready || isPending} onClick={start}>
            {isPending ? <Spinner /> : null}
            {isPending ? p.starting : p.import}
          </Button>
        </div>
      </SheetContent>
    </Sheet>
  )
}

function PlanBody({ plan }: { plan: ImportPlan }) {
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
              <h4 className="text-xs font-normal text-secondary uppercase">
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
