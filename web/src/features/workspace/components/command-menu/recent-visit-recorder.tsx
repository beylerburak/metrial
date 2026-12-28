import { useEffect } from "react"
import { useLocation } from "react-router"

import { stripLocale } from "@/i18n"
import { useIsOperator } from "@/features/auth"
import { useCustomers } from "@/features/customers"
import { useSubscriptions } from "@/features/subscriptions"
import { projectName } from "@/lib/project-name"

import {
  rememberRecentItem,
  type RecentItem,
} from "../../hooks/use-recent-items"

const DETAIL_ROUTE = /^\/(projects|subscriptions|customers)\/(\d+)\/?$/

/**
 * Records visits to subscription and customer pages for the palette's "Recent" group. Watches
 * the route only, so the detail pages need no code; names come from the (cached) list queries.
 */
export function RecentVisitRecorder() {
  const { pathname } = useLocation()
  const isOperator = useIsOperator()
  const match = DETAIL_ROUTE.exec(stripLocale(pathname))
  if (!match) return null
  const id = Number(match[2])
  if (match[1] !== "customers") return <SubscriptionVisit id={id} />
  return isOperator ? <CustomerVisit id={id} /> : null
}

function SubscriptionVisit({ id }: { id: number }) {
  const sub = useSubscriptions().data?.find((s) => s.id === id)
  useRemember(
    sub
      ? {
          kind: "subscription",
          id,
          label: projectName(sub),
          // Projects without a customer have none to show.
          detail: sub.customer_name,
        }
      : null
  )
  return null
}

function CustomerVisit({ id }: { id: number }) {
  const customer = useCustomers().data?.find((c) => c.id === id)
  useRemember(
    customer
      ? { kind: "customer", id, label: customer.name, detail: customer.email }
      : null
  )
  return null
}

function useRemember(item: RecentItem | null) {
  const kind = item?.kind
  const id = item?.id
  const label = item?.label
  const detail = item?.detail ?? null
  useEffect(() => {
    if (kind && id !== undefined && label !== undefined) {
      rememberRecentItem({ kind, id, label, detail })
    }
  }, [kind, id, label, detail])
}
