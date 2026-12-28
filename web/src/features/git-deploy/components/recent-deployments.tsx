import { useQueryClient } from "@tanstack/react-query"
import { useEffect, useRef, useState } from "react"

import { useDeploymentToasts } from "../hooks/use-deployment-toasts"
import { useRecentDeployments } from "../hooks/use-deployments"
import { DeploymentLogSheet } from "./deployment-log-sheet"
import { DeploymentsCard } from "./deployments-card"
import { RollbackDialog } from "./rollback-dialog"

type RecentDeploymentsProps = {
  /** Only projects without a customer. */
  own?: boolean
  title: string
  description: string
}

/** The latest deployments across projects, with their logs and rollback. */
export function RecentDeployments({
  own = false,
  title,
  description,
}: RecentDeploymentsProps) {
  const query = useRecentDeployments(own)
  const queryClient = useQueryClient()
  const [openId, setOpenId] = useState<number | null>(null)
  const [rollbackId, setRollbackId] = useState<number | null>(null)
  useDeploymentToasts(query.data)

  // A push may start one at any time: the project lists follow at once, not at their next poll.
  const newest = query.data?.map((d) => `${d.id}:${d.status}`).join()
  const seen = useRef(newest)
  useEffect(() => {
    if (seen.current !== undefined && seen.current !== newest) {
      void queryClient.invalidateQueries({ queryKey: ["subscriptions"] })
    }
    seen.current = newest
  }, [newest, queryClient])

  return (
    <>
      <DeploymentsCard
        query={query}
        onOpen={setOpenId}
        onRollback={setRollbackId}
        showSite
        title={title}
        description={description}
        urlPrefix="rd"
        pageSize={8}
        toolbar={false}
      />
      <DeploymentLogSheet
        deploymentId={openId}
        onClose={() => setOpenId(null)}
      />
      <RollbackDialog
        deploymentId={rollbackId}
        onClose={() => setRollbackId(null)}
      />
    </>
  )
}
