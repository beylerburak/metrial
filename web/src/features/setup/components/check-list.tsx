import {
  CircleCheckIcon,
  InfoIcon,
  OctagonAlertIcon,
  TriangleAlertIcon,
} from "lucide-react"
import type { ReactNode } from "react"

import { SectionCard } from "@/components/shared/section-card"
import { Badge } from "@/components/ui/badge"
import { useMessages } from "@/i18n"

import type { Level } from "../lib/checks"
import { setupMessages } from "../messages"

const ICON = {
  ok: CircleCheckIcon,
  warn: TriangleAlertIcon,
  fail: OctagonAlertIcon,
  info: InfoIcon,
} as const

const VARIANT = {
  ok: "success",
  warn: "warning",
  fail: "destructive",
  info: "secondary",
} as const

/** A bordered list of live checks under a section header. */
export function CheckList({
  title,
  description,
  actions,
  children,
}: {
  title: string
  description?: string
  actions?: ReactNode
  children: ReactNode
}) {
  return (
    <SectionCard
      title={title}
      description={description}
      actions={actions}
      as="ul"
    >
      {children}
    </SectionCard>
  )
}

/**
 * One check: status icon, title over a muted detail line, optional extra content (how to fix
 * it, an action), and the status badge on the right.
 */
export function CheckItem({
  level,
  title,
  detail,
  label,
  children,
}: {
  level: Level
  title: string
  detail?: ReactNode
  /** Badge text; defaults to the level's name. */
  label?: string
  children?: ReactNode
}) {
  const t = useMessages(setupMessages)
  const Icon = ICON[level]
  return (
    <li className="flex items-start gap-3 px-4 py-3">
      <Icon
        aria-hidden
        strokeWidth={1.5}
        className="mt-px size-[18px] shrink-0 text-secondary"
      />
      <div className="flex min-w-0 flex-1 flex-col gap-0.5">
        <p className="text-sm font-medium text-foreground">{title}</p>
        {detail ? (
          <p className="text-[13px] leading-[18px] wrap-anywhere text-secondary">
            {detail}
          </p>
        ) : null}
        {children ? (
          <div className="mt-2 flex flex-col gap-2">{children}</div>
        ) : null}
      </div>
      <Badge size="sm" variant={VARIANT[level]} className="mt-px">
        {label ?? t.level[level]}
      </Badge>
    </li>
  )
}
