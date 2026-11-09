import type { ReactNode } from "react"

import { SectionCard } from "@/components/shared/section-card"

import { useMessages } from "@/i18n"

import { activityMessages } from "../messages"
import { ActivityTable } from "./activity-table"

/** Compact feed of the latest log entries (dashboard). */
export function RecentActivity({
  title,
  actions,
  limit = 8,
}: {
  title: string
  /** Header buttons, e.g. a "View all" link. */
  actions?: ReactNode
  limit?: number
}) {
  const t = useMessages(activityMessages)

  return (
    <SectionCard as="div" bare title={title} actions={actions}>
      <ActivityTable
        limit={limit}
        toolbar={false}
        urlPrefix="recent"
        empty={t.empty}
      />
    </SectionCard>
  )
}
