import { Link } from "react-router"

import { SectionCard } from "@/components/shared/section-card"
import { useIsOperator } from "@/features/auth"
import { useLocalizedPath, useMessages } from "@/i18n"

import { activityMessages } from "../messages"
import { ActivityTable } from "./activity-table"

const LATEST = 5

/** The latest five log entries for one subscription (overview tab). */
export function SubscriptionActivitySection({
  subscriptionId,
}: {
  subscriptionId: number
}) {
  const t = useMessages(activityMessages)
  const isOperator = useIsOperator()
  const localize = useLocalizedPath()

  return (
    <SectionCard
      as="div"
      bare
      title={t.section.title}
      actions={
        // The full log page is admin-only.
        isOperator ? (
          <Link
            to={localize(`/activity?subscription=${subscriptionId}`)}
            className="rounded-xs text-sm text-muted-foreground outline-none hover:text-foreground hover:underline kbd:focus-visible:ring-2 kbd:focus-visible:ring-ring/40"
          >
            {t.section.viewAll}
          </Link>
        ) : undefined
      }
    >
      <ActivityTable
        scope={{ subscriptionId }}
        limit={LATEST}
        toolbar={false}
        urlPrefix="act"
        empty={{ title: t.section.empty }}
      />
    </SectionCard>
  )
}
