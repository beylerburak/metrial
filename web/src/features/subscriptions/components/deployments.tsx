import { useDomains } from "@/features/domains"
import { SubscriptionGitSection } from "@/features/git-deploy"

import { isOwn } from "../lib/record-tabs"
import type { Subscription } from "../types"

type DeploymentsProps = {
  record: Subscription
  suspended: boolean
  /** Opens the git settings of a site. */
  onOpenSite: (domainId: number) => void
  onOpenDomains: () => void
}

/** The deploy tab; an own project without a repository connects one to its main domain here. */
export function Deployments({ record, ...props }: DeploymentsProps) {
  const domains = useDomains(record.id)
  const main = domains.data?.find((d) => d.kind === "main")
  return (
    <SubscriptionGitSection
      subscriptionId={record.id}
      onConnect={
        isOwn(record) && main ? () => props.onOpenSite(main.id) : undefined
      }
      {...props}
    />
  )
}
