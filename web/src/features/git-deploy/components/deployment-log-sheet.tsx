import { RocketIcon } from "lucide-react"

import { Callout } from "@/components/shared/callout"
import { DetailPeek } from "@/components/shared/detail-peek"
import { Spinner } from "@/components/ui/spinner"
import { buildsMessages } from "@/features/builds"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"
import { useFormatters } from "@/lib/use-formatters"

import { useDeployment } from "../hooks/use-deployment"
import { formatDuration, shortSha } from "../lib/deployment"
import { gitDeployMessages } from "../messages"
import { DeploymentStatusBadge } from "./deployment-status-badge"

type DeploymentLogSheetProps = {
  /** The deployment to show; `null` keeps the sheet closed. */
  deploymentId: number | null
  onClose: () => void
}

/** Side peek with a deployment's details and its full log in a scrollable mono area. */
export function DeploymentLogSheet({
  deploymentId,
  onClose,
}: DeploymentLogSheetProps) {
  const t = useMessages(gitDeployMessages)
  const { queue } = useMessages(buildsMessages)
  const { formatDateTime, formatMegabytes } = useFormatters()
  const errorMessage = useErrorMessage()
  const query = useDeployment(deploymentId)
  const deployment = query.data

  return (
    <DetailPeek
      open={deploymentId !== null}
      onOpenChange={(open) => !open && onClose()}
      icon={RocketIcon}
      title={t.log.title(deploymentId ?? 0)}
      description={t.deployments.title}
      actions={
        deployment ? <DeploymentStatusBadge status={deployment.status} /> : null
      }
    >
      {query.isError ? (
        <Callout
          icon={RocketIcon}
          variant="warning"
          lead={errorMessage(query.error)}
        />
      ) : null}
      {deployment ? (
        <>
          <dl className="grid grid-cols-[auto_minmax(0,1fr)] gap-x-6 gap-y-1.5 text-sm">
            {deployment.commit_sha ? (
              <>
                <dt className="text-secondary">{t.log.commit}</dt>
                <dd className="flex min-w-0 items-baseline gap-2">
                  <span className="font-mono text-gray-alpha-700">
                    {shortSha(deployment.commit_sha)}
                  </span>
                  <span className="truncate">{deployment.commit_message}</span>
                </dd>
              </>
            ) : null}
            <dt className="text-secondary">{t.log.started}</dt>
            <dd>
              {formatDateTime(deployment.started_at ?? deployment.created_at)}
            </dd>
            {deployment.trigger_reason ? (
              <>
                <dt className="text-secondary">{t.log.triggeredBy}</dt>
                <dd>{deployment.trigger_reason}</dd>
              </>
            ) : null}
            {deployment.build_peak_mb !== null &&
            deployment.build_memory_mb !== null ? (
              <>
                <dt className="text-secondary">{queue.logPeak}</dt>
                <dd
                  className={
                    deployment.build_oom
                      ? "text-error tabular-nums"
                      : "text-gray-alpha-700 tabular-nums"
                  }
                >
                  {queue.logPeakValue(
                    formatMegabytes(deployment.build_peak_mb),
                    formatMegabytes(deployment.build_memory_mb)
                  )}
                  {deployment.build_oom ? ` · ${queue.oom}` : ""}
                </dd>
              </>
            ) : null}
            <dt className="text-secondary">{t.log.duration}</dt>
            <dd className="text-gray-alpha-700 tabular-nums">
              {formatDuration(deployment.started_at, deployment.finished_at) ||
                "—"}
            </dd>
          </dl>
          <pre
            tabIndex={0}
            className="min-h-0 flex-1 overflow-auto rounded-xl border bg-gray-alpha-50 p-4 font-mono text-xs leading-5 break-all whitespace-pre-wrap focus-ring"
          >
            {deployment.log || t.log.empty}
          </pre>
        </>
      ) : query.isPending && deploymentId !== null ? (
        <div className="flex items-center gap-2 text-sm text-secondary">
          <Spinner /> {t.log.loading}
        </div>
      ) : null}
    </DetailPeek>
  )
}
