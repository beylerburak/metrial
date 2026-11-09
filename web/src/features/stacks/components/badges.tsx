import { Badge } from "@/components/ui/badge"
import { AppStateBadge } from "@/features/apps"
import { useMessages } from "@/i18n"

import { stacksMessages } from "../messages"
import type { Stack } from "../types"

/** Pod state when known, else the desired state (up / down). */
export function StackStateBadge({ stack }: { stack: Stack }) {
  const t = useMessages(stacksMessages)
  if (stack.pod) return <AppStateBadge status={stack.pod} />
  return (
    <Badge variant={stack.running ? "success" : "secondary"} size="sm">
      {stack.running ? t.desired.up : t.desired.down}
    </Badge>
  )
}

export function DesiredBadge({ running }: { running: boolean }) {
  const t = useMessages(stacksMessages)
  return (
    <Badge variant={running ? "info" : "secondary"} size="sm">
      {running ? t.desired.up : t.desired.down}
    </Badge>
  )
}
