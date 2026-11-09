import { Badge } from "@/components/ui/badge"
import { useMessages } from "@/i18n"

import { activityMessages } from "../messages"
import type { ActionResult } from "../types"

const VARIANTS = { ok: "primary", error: "destructive" } as const

/** Result pill: ok is the inverted foreground pill (gray-alpha-200), failed the red one. */
export function ActionResultBadge({ result }: { result: ActionResult }) {
  const t = useMessages(activityMessages)

  return <Badge variant={VARIANTS[result]}>{t.result[result]}</Badge>
}
