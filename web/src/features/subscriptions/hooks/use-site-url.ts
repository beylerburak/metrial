import { useState } from "react"

import { useDomains } from "@/features/domains"

/** The site's address: https when its main domain has a valid certificate, else http. */
export function useSiteUrl(subscriptionId: number, domain: string): string {
  const domains = useDomains(subscriptionId)
  const [now] = useState(() => Date.now())
  const certificate = domains.data?.find((d) => d.name === domain)?.certificate
  const secure =
    certificate != null && new Date(certificate.expires_at).getTime() > now
  return `${secure ? "https" : "http"}://${domain}`
}
