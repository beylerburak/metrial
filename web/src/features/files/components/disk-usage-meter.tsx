import { HardDriveIcon } from "lucide-react"

import { Progress } from "@/components/ui/progress"
import { INTL_LOCALES, useLocale, useMessages } from "@/i18n"
import { cn } from "@/lib/utils"

import { useDiskUsage } from "../hooks/use-files-queries"
import { formatBytes } from "../lib/format"
import { filesMessages } from "../messages"

/** Used bytes of the home against the plan quota. */
export function DiskUsageMeter({
  subscriptionId,
  className,
}: {
  subscriptionId: number
  className?: string
}) {
  const t = useMessages(filesMessages).usage
  const locale = INTL_LOCALES[useLocale()]
  const { data } = useDiskUsage(subscriptionId)
  if (!data) {
    return null
  }
  const used = formatBytes(data.bytes, locale)
  const quota = data.quota_bytes
  const percent = quota ? Math.min(100, (data.bytes / quota) * 100) : 0
  const label = quota
    ? t.of(used, formatBytes(quota, locale))
    : t.unlimited(used)

  return (
    <div
      className={cn(
        "flex items-center gap-2 text-xm text-secondary",
        className
      )}
      title={t.label}
    >
      <HardDriveIcon
        className="size-4 shrink-0"
        strokeWidth={1.5}
        aria-hidden
      />
      {quota ? (
        <Progress
          value={percent}
          className="w-24"
          aria-label={t.label}
          indicatorClassName={percent > 90 ? "bg-destructive" : undefined}
        />
      ) : null}
      <span className="whitespace-nowrap tabular-nums">{label}</span>
    </div>
  )
}
