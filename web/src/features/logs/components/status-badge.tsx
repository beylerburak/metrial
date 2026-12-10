import {
  ArrowRightIcon,
  CircleCheckIcon,
  CircleXIcon,
  OctagonAlertIcon,
  TriangleAlertIcon,
} from "lucide-react"

import { Badge } from "@/components/ui/badge"
import { useMessages } from "@/i18n"

import { logsMessages } from "../messages"
import type { LogLine } from "../types"

/** The status of a line: access lines by status class (colour and icon), error log lines apart. */
export function StatusBadge({
  line,
}: {
  line: Pick<LogLine, "kind" | "status">
}) {
  const t = useMessages(logsMessages)
  if (line.kind === "error" || line.status === null) {
    return (
      <Badge variant="destructive" size="sm">
        <OctagonAlertIcon aria-hidden />
        {t.errorBadge}
      </Badge>
    )
  }
  const hue = Math.floor(line.status / 100)
  const [variant, Icon] =
    hue >= 5
      ? (["destructive", CircleXIcon] as const)
      : hue === 4
        ? (["warning", TriangleAlertIcon] as const)
        : hue === 3
          ? (["info", ArrowRightIcon] as const)
          : (["success", CircleCheckIcon] as const)
  return (
    <Badge
      variant={variant}
      size="sm"
      className="tabular-nums"
      aria-label={t.statusLabel(line.status)}
    >
      <Icon aria-hidden />
      {line.status}
    </Badge>
  )
}
