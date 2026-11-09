import { Badge } from "@/components/ui/badge"
import { Spinner } from "@/components/ui/spinner"
import { buildsMessages, useQueueReasonText } from "@/features/builds"
import { useMessages } from "@/i18n"
import { useFormatters } from "@/lib/use-formatters"

import { gitDeployMessages } from "../messages"
import type { Deployment, DeploymentStatus } from "../types"

const VARIANTS = {
  queued: "secondary",
  running: "info",
  succeeded: "success",
  failed: "destructive",
} as const satisfies Record<DeploymentStatus, string>

export function DeploymentStatusBadge({
  status,
}: {
  status: DeploymentStatus
}) {
  const { deployments } = useMessages(gitDeployMessages)

  return (
    <Badge size="sm" variant={VARIANTS[status]}>
      {status === "running" ? <Spinner className="size-3" /> : null}
      {deployments.status[status]}
    </Badge>
  )
}

/** Second line under the badge: why a queued deployment waits, or that a build ran out of memory. */
export function DeploymentStatusNote({
  deployment,
}: {
  deployment: Deployment
}) {
  const { deployments } = useMessages(gitDeployMessages)
  const reasonText = useQueueReasonText()

  if (deployment.status === "queued") {
    const reason = reasonText(deployment)
    if (!reason) return null
    return (
      <span className="text-xm text-secondary">
        {deployment.queue_position !== null
          ? deployments.queueNote(reason, deployment.queue_position)
          : reason}
      </span>
    )
  }
  if (deployment.build_oom) {
    return <OomMarker deployment={deployment} />
  }
  return null
}

/** Destructive "Out of memory" marker; the tooltip shows peak and limit. */
export function OomMarker({ deployment }: { deployment: Deployment }) {
  const { queue } = useMessages(buildsMessages)
  const { formatMegabytes } = useFormatters()
  const detail =
    deployment.build_peak_mb !== null && deployment.build_memory_mb !== null
      ? queue.logPeakValue(
          formatMegabytes(deployment.build_peak_mb),
          formatMegabytes(deployment.build_memory_mb)
        )
      : queue.oomHint
  return (
    <span className="text-xm text-error" title={queue.oomHint}>
      {queue.oom} · {detail}
    </span>
  )
}
