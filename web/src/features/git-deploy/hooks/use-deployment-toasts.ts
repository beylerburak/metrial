import { useEffect, useRef } from "react"
import { toast } from "sonner"

import { useMessages } from "@/i18n"

import { gitDeployMessages } from "../messages"
import { isActive } from "../lib/deployment"
import type { Deployment, DeploymentStatus } from "../types"

/** Toasts when a deployment that was queued/running in an earlier poll has finished. */
export function useDeploymentToasts(deployments: Deployment[] | undefined) {
  const t = useMessages(gitDeployMessages)
  const seen = useRef(new Map<number, DeploymentStatus>())

  useEffect(() => {
    for (const deployment of deployments ?? []) {
      const before = seen.current.get(deployment.id)
      if (before && isActive(before) && !isActive(deployment.status)) {
        if (deployment.status === "succeeded") {
          toast.success(t.deploySucceeded)
        } else {
          toast.error(t.deployFailed)
        }
      }
      seen.current.set(deployment.id, deployment.status)
    }
  }, [deployments, t])
}
