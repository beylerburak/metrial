import { Progress } from "@/components/ui/progress"
import { useMessages } from "@/i18n"

import { useFormatBytes } from "../lib/use-format-bytes"
import { mailMessages } from "../messages"
import type { Mailbox } from "../types"

const MB = 1024 * 1024

/** Compact "x of y" text with a thin bar of a mailbox's usage against its quota. */
export function QuotaUsage({ mailbox }: { mailbox: Mailbox }) {
  const t = useMessages(mailMessages).mailboxes
  const formatBytes = useFormatBytes()
  const used = mailbox.used_bytes ?? 0
  const quota = mailbox.quota_mb * MB
  const percent = quota > 0 ? Math.min(100, (used / quota) * 100) : 0
  const tone =
    percent >= 90 ? "bg-destructive" : percent >= 75 ? "bg-chart-1" : undefined
  const text =
    used === 0
      ? `${t.noMail} · ${quota > 0 ? formatBytes(quota) : t.unlimited}`
      : quota > 0
        ? t.of(formatBytes(used), formatBytes(quota))
        : t.usedUnlimited(formatBytes(used))

  return (
    <div className="flex min-w-32 flex-col gap-1.5">
      <span className="text-sm text-foreground tabular-nums">
        {text}
      </span>
      {quota > 0 ? (
        <Progress
          value={percent}
          aria-label={text}
          className="h-1"
          indicatorClassName={tone}
        />
      ) : null}
    </div>
  )
}
