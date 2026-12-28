import {
  CircleAlertIcon,
  OctagonAlertIcon,
  type LucideIcon,
} from "lucide-react"
import type { ReactNode } from "react"
import { Link } from "react-router"

import {
  SummaryStrip,
  type SummaryItem,
} from "@/components/shared/summary-strip"
import { Skeleton } from "@/components/ui/skeleton"
import { AttentionList } from "@/features/attention"
import { useMessages } from "@/i18n"
import { useFormatters } from "@/lib/use-formatters"
import { cn } from "@/lib/utils"

import { useSubscriptionHealth } from "../hooks/use-subscription-health"
import { subscriptionsMessages } from "../messages"
import { expiringInDays } from "../lib/status"
import { isOwn, showsFeature } from "../lib/record-tabs"
import type { SubscriptionDetail, SubscriptionHealth } from "../types"

type Tone = "ok" | "warning" | "critical" | "muted"

const TONE: Record<Tone, string> = {
  ok: "",
  warning: "text-amber-800",
  critical: "text-error",
  muted: "text-secondary",
}

/** A value with its tone and, when it is not fine, an icon (colour is never the only cue). */
function Value({
  tone = "ok",
  icon: Icon,
  children,
}: {
  tone?: Tone
  icon?: LucideIcon
  children: ReactNode
}) {
  return (
    <span
      className={cn("inline-flex max-w-full items-center gap-1", TONE[tone])}
    >
      {Icon ? (
        <Icon aria-hidden className="size-4 shrink-0" strokeWidth={1.5} />
      ) : null}
      <span className="truncate">{children}</span>
    </span>
  )
}

/** Disk use as a tone: amber from 90% of the limit, red at the limit. */
function diskTone(percent: number | null): Tone {
  if (percent === null) return "ok"
  if (percent >= 100) return "critical"
  return percent >= 90 ? "warning" : "ok"
}

function useHealthItems(
  subscription: SubscriptionDetail,
  health: SubscriptionHealth
): SummaryItem[] {
  const messages = useMessages(subscriptionsMessages)
  const t = messages.detail.health
  const { summary } = messages.detail
  const { formatDay, formatRelative, formatMegabytes } = useFormatters()
  const bytes = (n: number) => formatMegabytes(n / (1024 * 1024))
  const { certificate: cert, last_backup: backup, uptime, disk } = health

  const endsAt = subscription.ends_at
  const term =
    endsAt === null ? (
      <span title={summary.noEndHint}>{messages.noEnd}</span>
    ) : subscription.suspend_reason === "expired" ? (
      <Value tone="critical" icon={OctagonAlertIcon}>
        {formatDay(endsAt)}
      </Value>
    ) : expiringInDays(subscription) !== null ? (
      <Value tone="warning" icon={CircleAlertIcon}>
        {summary.until(formatDay(endsAt))}
      </Value>
    ) : (
      <Value>{summary.until(formatDay(endsAt))}</Value>
    )

  const certificate = (() => {
    switch (cert.state) {
      case "valid":
        return <Value>{t.certValid(cert.days_left)}</Value>
      case "expiring":
        return (
          <Value tone="warning" icon={CircleAlertIcon}>
            {t.certExpiring(cert.days_left)}
          </Value>
        )
      case "expired":
        return (
          <Value tone="critical" icon={OctagonAlertIcon}>
            {t.certExpired}
          </Value>
        )
      case "selfsigned":
        return (
          <Value tone="warning" icon={CircleAlertIcon}>
            {t.certSelfSigned}
          </Value>
        )
      default:
        return <Value tone="muted">{t.certNone}</Value>
    }
  })()

  const lastBackup = !backup ? (
    <Value tone="warning" icon={CircleAlertIcon}>
      {t.backupNever}
    </Value>
  ) : backup.status === "failed" ? (
    <Value tone="critical" icon={OctagonAlertIcon}>
      {t.backupFailed}
    </Value>
  ) : backup.status === "running" ? (
    <Value tone="muted">{t.backupRunning}</Value>
  ) : (
    <Value>{formatRelative(backup.at)}</Value>
  )

  const uptimeValue = !uptime ? (
    <Value tone="muted">{t.notMonitored}</Value>
  ) : uptime.up === false ? (
    <Value tone="critical" icon={OctagonAlertIcon}>
      {t.uptimeDown}
    </Value>
  ) : (
    <Value>{t.uptimePercent(uptime.percent_7d)}</Value>
  )

  const tone = diskTone(disk.percent)
  const diskValue =
    disk.used_bytes === null ? (
      <Value tone="muted">{t.diskUnknown}</Value>
    ) : (
      <Value
        tone={tone}
        icon={
          tone === "critical"
            ? OctagonAlertIcon
            : tone === "warning"
              ? CircleAlertIcon
              : undefined
        }
      >
        {disk.limit_bytes === null
          ? t.diskUsed(bytes(disk.used_bytes))
          : t.diskOf(bytes(disk.used_bytes), bytes(disk.limit_bytes))}
      </Value>
    )

  // An own project without an end has no term to speak of.
  const hasTerm = subscription.customer_id !== null || endsAt !== null

  return [
    ...(hasTerm ? [{ label: summary.term, value: term }] : []),
    subscription.address
      ? { label: t.certificate, value: certificate }
      : {
          label: messages.form.domain,
          value: <Value tone="muted">{messages.own.noDomain}</Value>,
        },
    {
      label: t.backup,
      // A project may have no Backups tab: this is the way there.
      value: isOwn(subscription) ? (
        <Link
          to="?tab=backups"
          className="rounded-sm underline-offset-4 focus-ring hover:underline"
        >
          {lastBackup}
        </Link>
      ) : (
        lastBackup
      ),
    },
    ...(subscription.address ? [{ label: t.uptime, value: uptimeValue }] : []),
    { label: t.disk, value: diskValue, className: "sm:flex-[1.6]" },
    ...(showsFeature(subscription, "php")
      ? [
          {
            label: t.php,
            value: health.php_version ? (
              <Value>{health.php_version}</Value>
            ) : (
              <Value tone="muted">{t.phpOff}</Value>
            ),
          },
        ]
      : []),
  ]
}

function Strip({
  subscription,
  health,
}: {
  subscription: SubscriptionDetail
  health: SubscriptionHealth
}) {
  const t = useMessages(subscriptionsMessages).detail.health
  const items = useHealthItems(subscription, health)
  return <SummaryStrip aria-label={t.label} items={items} />
}

/**
 * "Is it OK?" at the top of a subscription's Overview: a summary strip (term, certificate,
 * last backup, uptime, disk, PHP) and, only when there is something, the attention list.
 */
export function SubscriptionHealthSection({
  subscription,
}: {
  subscription: SubscriptionDetail
}) {
  const query = useSubscriptionHealth(subscription.id)
  const health = query.data

  if (!health) {
    return query.isError ? null : (
      <Skeleton className="h-[74px] w-full rounded-xl" />
    )
  }
  return (
    <>
      <Strip subscription={subscription} health={health} />
      <AttentionList
        id="subscription-attention"
        items={health.attention}
        scoped
        hideWhenEmpty
      />
    </>
  )
}
