import { Badge } from "@/components/ui/badge"
import { useMessages } from "@/i18n"

import { activityMessages } from "../messages"
import type { ActionResult } from "../types"

/** Result of an action: success is quiet text, a failure the red pill. */
export function ActionResultBadge({ result }: { result: ActionResult }) {
  const t = useMessages(activityMessages)

  if (result === "ok") {
    return <span className="text-secondary">{t.result.ok}</span>
  }
  return <Badge variant="destructive">{t.result[result]}</Badge>
}
