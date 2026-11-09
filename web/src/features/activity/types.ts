export type ActorKind =
  "user" | "customer" | "cli" | "mcp" | "system" | "webhook"

export type ActionResult = "ok" | "error"

export type ActionEntry = {
  id: number
  /** ISO timestamp. */
  at: string
  actor_kind: ActorKind
  actor_label: string
  /** e.g. "subscription.suspend". */
  action: string
  target_type: string | null
  target_id: string | null
  target_label: string | null
  subscription_id: number | null
  result: ActionResult
  error: string | null
  detail: Record<string, unknown>
  /** Client address of the request (web UI, HTTP MCP, webhooks); null otherwise. */
  ip: string | null
}

export type ActionsPage = {
  items: ActionEntry[]
  /** Pass as `before` to load the next older page; null when there are no more. */
  next_before: number | null
}

export type ActionFilters = {
  subscriptionId?: number
  /** Entries about the customer and any of its subscriptions. */
  customerId?: number
  /** Exact action name or a prefix ending in ".*". */
  action?: string
  actor?: string
  limit?: number
}
