export type SearchHitKind = "subscription" | "customer" | "domain"

export type SearchHit = {
  kind: SearchHitKind
  id: number
  /** Domain or customer name. */
  label: string
  /** Customer of a subscription, email of a customer, subscription of a domain. */
  detail: string | null
  subscription_id: number | null
}
