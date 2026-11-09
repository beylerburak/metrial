import { Badge } from "@/components/ui/badge"
import { useMessages } from "@/i18n"

import { cronMessages } from "../messages"
import type { CronRun } from "../types"

const VARIANTS = {
  success: "success",
  running: "info",
  danger: "destructive",
} as const

/** Outcome of one run: succeeded, running, or failed with its exit code. */
export function RunResultBadge({ run }: { run: CronRun }) {
  const t = useMessages(cronMessages)
  const variant =
    run.result === "success"
      ? VARIANTS.success
      : run.result === "running"
        ? VARIANTS.running
        : VARIANTS.danger
  const label = t.results[run.result] ?? run.result
  const code =
    run.exit_code !== null && run.exit_code !== 0
      ? ` · ${t.exitCode(run.exit_code)}`
      : ""
  return <Badge size="sm" variant={variant}>{`${label}${code}`}</Badge>
}
