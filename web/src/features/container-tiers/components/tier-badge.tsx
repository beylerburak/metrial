import { Badge } from "@/components/ui/badge"
import { useMessages } from "@/i18n"

import { isTier, tierAllows } from "../lib/tiers"
import { containerTiersMessages } from "../messages"
import type { ContainerTier } from "../types"

const VARIANT = {
  standard: "secondary",
  extended: "info",
  trusted: "warning",
} as const

/** A tier as a small badge; unknown values show as text. */
export function TierBadge({
  tier,
  title,
  size = "sm",
}: {
  tier: string
  title?: string
  size?: "sm" | "xs"
}) {
  const t = useMessages(containerTiersMessages)
  if (!isTier(tier)) {
    return (
      <Badge variant="outline" size={size} title={title}>
        {tier}
      </Badge>
    )
  }
  return (
    <Badge variant={VARIANT[tier]} size={size} title={title}>
      {t.tiers[tier]}
    </Badge>
  )
}

/**
 * What something needs against the subscription's ceiling: "Needs Extended" (red when the
 * ceiling is lower), "Rootful" when the stack runs rootful, the ceiling as a tooltip.
 */
export function TierNeedBadge({
  need,
  ceiling,
  rootful,
}: {
  need: string
  ceiling: string
  rootful?: boolean
}) {
  const t = useMessages(containerTiersMessages)
  const label = (x: string) => (isTier(x) ? t.tiers[x] : x)
  const over =
    isTier(need) &&
    isTier(ceiling) &&
    !tierAllows(ceiling as ContainerTier, need)
  return (
    <span className="inline-flex items-center gap-1.5">
      <Badge
        variant={
          over ? "destructive" : isTier(need) ? VARIANT[need] : "outline"
        }
        size="sm"
        title={t.ofSubscription(label(ceiling))}
      >
        {t.needs(label(need))}
      </Badge>
      {rootful ? (
        <Badge variant="warning" size="sm">
          {t.rootful}
        </Badge>
      ) : null}
    </span>
  )
}
