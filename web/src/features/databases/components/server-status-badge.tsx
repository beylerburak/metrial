import { Badge } from "@/components/ui/badge"
import { useMessages } from "@/i18n"

import { databasesMessages } from "../messages"
import type { DatabaseServerStatus } from "../types"

const VARIANTS: Record<
  DatabaseServerStatus,
  "success" | "destructive" | "default"
> = {
  ok: "success",
  error: "destructive",
  unconfigured: "default",
}

export function ServerStatusBadge({
  status,
}: {
  status: DatabaseServerStatus
}) {
  const t = useMessages(databasesMessages).servers
  return (
    <Badge size="sm" variant={VARIANTS[status]}>
      {t.status[status]}
    </Badge>
  )
}
