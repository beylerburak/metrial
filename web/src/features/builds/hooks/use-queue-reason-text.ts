import { useMessages } from "@/i18n"
import { useFormatters } from "@/lib/use-formatters"

import { buildsMessages } from "../messages"
import type { QueueReason } from "../types"

type QueueInfo = {
  queue_reason: QueueReason | null
  queue_need_mb: number | null
  queue_free_mb: number | null
}

/** Readable "why is it waiting" text for a queued deployment. */
export function useQueueReasonText() {
  const { queue: t } = useMessages(buildsMessages)
  const { formatMegabytes } = useFormatters()
  return (info: QueueInfo): string | null => {
    if (!info.queue_reason) return null
    if (
      info.queue_reason === "memory" &&
      info.queue_need_mb !== null &&
      info.queue_free_mb !== null
    ) {
      return t.memoryDetail(
        formatMegabytes(info.queue_need_mb),
        formatMegabytes(info.queue_free_mb)
      )
    }
    return t.reason[info.queue_reason]
  }
}
