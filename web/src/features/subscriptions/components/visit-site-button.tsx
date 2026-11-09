import { ExternalLinkIcon } from "lucide-react"

import { Button } from "@/components/ui/button"
import { useMessages } from "@/i18n"

import { useSiteUrl } from "../hooks/use-site-url"
import { subscriptionsMessages } from "../messages"
import type { SubscriptionDetail } from "../types"

/** Opens the live site in a new tab (https once the main domain has a valid certificate). */
export function VisitSiteButton({
  subscription,
}: {
  subscription: SubscriptionDetail
}) {
  const { detail } = useMessages(subscriptionsMessages)
  const url = useSiteUrl(subscription.id, subscription.domain)

  return (
    <Button variant="outline" asChild>
      <a href={url} target="_blank" rel="noopener noreferrer">
        <ExternalLinkIcon />
        {detail.visitSite}
      </a>
    </Button>
  )
}
