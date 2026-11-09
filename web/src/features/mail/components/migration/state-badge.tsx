import { LoaderCircleIcon } from "lucide-react"

import { Badge } from "@/components/ui/badge"
import { useMessages } from "@/i18n"

import { migrationMessages } from "../../migration-messages"
import type { RemoteState } from "../../migration-types"

const VARIANTS = {
  remote: "info",
  syncing: "warning",
  final: "warning",
  local: "success",
} as const

/** Where a domain's mail is: old server, being moved, or here. */
export function StateBadge({ state }: { state: RemoteState }) {
  const t = useMessages(migrationMessages).states
  const moving = state === "syncing" || state === "final"
  return (
    <Badge variant={VARIANTS[state]} size="sm">
      {moving ? (
        <LoaderCircleIcon strokeWidth={1.5} className="animate-spin" />
      ) : null}
      {t[state]}
    </Badge>
  )
}
