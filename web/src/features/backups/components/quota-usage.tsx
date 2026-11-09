import { PageFootnote } from "@/components/shared/page"
import { useMessages } from "@/i18n"
import { useFormatters } from "@/lib/use-formatters"

import { backupsMessages } from "../messages"
import type { BackupQuota } from "../types"

/** Local backup usage against the plan's quota (0 = unlimited), as the table's footnote. */
export function QuotaUsage({ quota }: { quota: BackupQuota }) {
  const t = useMessages(backupsMessages).quota
  const { formatMegabytes } = useFormatters()
  const usedMb = quota.used_bytes / 1024 / 1024
  const count =
    quota.max_count > 0
      ? `${t.count} ${quota.used_count} / ${quota.max_count}`
      : `${t.count} ${quota.used_count} (${t.unlimited})`
  const size =
    quota.max_mb > 0
      ? `${t.size} ${formatMegabytes(usedMb)} / ${formatMegabytes(quota.max_mb)}`
      : `${t.size} ${formatMegabytes(usedMb)} (${t.unlimited})`
  return (
    <PageFootnote className="mt-2">
      <span data-testid="backup-quota">{t.line(count, size)}</span>
    </PageFootnote>
  )
}
