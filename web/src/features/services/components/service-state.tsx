import { Badge } from "@/components/ui/badge"
import { useMessages } from "@/i18n"

import { servicesMessages } from "../messages"

const VARIANT = {
  active: "success",
  failed: "destructive",
  activating: "warning",
  deactivating: "warning",
  reloading: "warning",
} as const

/** State as a Badge: the word is always shown, colour only supports it. */
export function ServiceState({ state }: { state: string }) {
  const t = useMessages(servicesMessages)

  return (
    <Badge
      size="sm"
      variant={VARIANT[state as keyof typeof VARIANT] ?? "default"}
    >
      {t.states[state] ?? state}
    </Badge>
  )
}
