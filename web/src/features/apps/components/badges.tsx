import { Badge } from "@/components/ui/badge"
import { useMessages } from "@/i18n"

import { stateKey, stateTone, type StateTone } from "../lib/format"
import { appsMessages } from "../messages"
import { isApp, type AppStatus, type Runtime } from "../types"

const TONES = {
  success: "success",
  info: "info",
  danger: "destructive",
  neutral: "secondary",
} as const satisfies Record<StateTone, string>

export function RuntimeBadge({ runtime }: { runtime: Runtime }) {
  const t = useMessages(appsMessages)
  return (
    <Badge variant={isApp(runtime) ? "default" : "outline"} size="sm">
      {t.runtimes[runtime]}
    </Badge>
  )
}

export function AppStateBadge({ status }: { status: AppStatus }) {
  const t = useMessages(appsMessages)
  const key = stateKey(status)
  return (
    <Badge variant={TONES[stateTone(status)]} size="sm">
      {t.states[key] ?? key}
    </Badge>
  )
}
