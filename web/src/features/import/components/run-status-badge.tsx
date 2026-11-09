import { CheckIcon, CircleDashedIcon, MinusIcon, XIcon } from "lucide-react"

import { Badge } from "@/components/ui/badge"
import { Spinner } from "@/components/ui/spinner"
import { useMessages } from "@/i18n"

import { importMessages } from "../messages"
import type { RunStatus, StepStatus } from "../types"

const VARIANT = {
  queued: "secondary",
  running: "info",
  done: "success",
  failed: "destructive",
  cancelled: "default",
} as const

export function RunStatusBadge({ status }: { status: RunStatus }) {
  const t = useMessages(importMessages).runs
  return (
    <Badge size="sm" variant={VARIANT[status]}>
      {status === "running" ? <Spinner className="size-3" /> : null}
      {t.status[status]}
    </Badge>
  )
}

/** Status glyph of one step, 20px. */
export function StepIcon({ status }: { status: StepStatus }) {
  const label = useMessages(importMessages).run.stepStatus[status]
  const base = "size-5 shrink-0"
  switch (status) {
    case "running":
      return <Spinner className={base} aria-label={label} />
    case "done":
      return (
        <CheckIcon
          aria-label={label}
          strokeWidth={1.5}
          className={`${base} text-green-700`}
        />
      )
    case "failed":
      return (
        <XIcon
          aria-label={label}
          strokeWidth={1.5}
          className={`${base} text-error`}
        />
      )
    case "skipped":
      return (
        <MinusIcon
          aria-label={label}
          strokeWidth={1.5}
          className={`${base} text-subtle`}
        />
      )
    default:
      return (
        <CircleDashedIcon
          aria-label={label}
          strokeWidth={1.5}
          className={`${base} text-subtle`}
        />
      )
  }
}
