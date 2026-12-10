import type { ReactNode } from "react"
import type { LucideIcon } from "lucide-react"

export type FlowTone = "success" | "warning" | "danger" | "neutral" | "info"

export type FlowNode = {
  id: string
  title: string
  /** One line, truncated. */
  subtitle?: string
  /** A `<TechLogo>` or a lucide icon element. */
  icon: ReactNode
  status?: { tone: FlowTone; label: string; icon?: LucideIcon }
  /** Right side of the status row ("312 MB", "HTTPS"). */
  meta?: string
  metaIcon?: LucideIcon
  /** Strip rows attached under the card (volumes). */
  footer?: { icon: LucideIcon; label: string }[]
  /** Pin to the first / last layer (entry points / data). */
  rank?: "top" | "bottom"
  /** Stopped / suspended look. */
  muted?: boolean
  /** The card becomes a button. */
  onSelect?: () => void
}

export type FlowEdge = {
  from: string
  to: string
  variant: "solid" | "dashed" | "dotted"
  /** Small pill on the line (route path "/api/", "301"). */
  label?: string
  /** Hover tooltip text for the line. */
  title?: string
}
