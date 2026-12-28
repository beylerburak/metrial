import { ExternalLinkIcon, PlusIcon } from "lucide-react"
import { Link, useSearchParams } from "react-router"

import { Button } from "@/components/ui/button"
import { ADD_DOMAIN_SEARCH } from "@/features/domains"
import { useMessages } from "@/i18n"

import { useSiteUrl } from "../hooks/use-site-url"
import { subscriptionsMessages } from "../messages"
import type { SubscriptionDetail } from "../types"

/**
 * Opens the live site in a new tab (https once the main domain has a valid certificate); a project
 * without a domain gets the way to add one instead.
 */
export function VisitSiteButton({
  subscription,
}: {
  subscription: SubscriptionDetail
}) {
  const { detail, own } = useMessages(subscriptionsMessages)
  const url = useSiteUrl(subscription.id, subscription.address)

  // The Domains tab has the button itself.
  const [search] = useSearchParams()
  if (!url && search.get("tab") === "domains") return null

  return (
    <Button variant="outline" asChild>
      {url ? (
        <a href={url} target="_blank" rel="noopener noreferrer">
          <ExternalLinkIcon />
          {detail.visitSite}
        </a>
      ) : (
        <Link to={ADD_DOMAIN_SEARCH}>
          <PlusIcon />
          {own.addDomain}
        </Link>
      )}
    </Button>
  )
}
