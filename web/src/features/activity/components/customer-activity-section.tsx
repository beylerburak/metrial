import { useMessages } from "@/i18n"

import { activityMessages } from "../messages"
import { ActivityTable } from "./activity-table"

/**
 * One customer's activity (its own record and all its subscriptions) in the same DataView the
 * action log page uses, without the toolbar, with "Load more" paging.
 */
export function CustomerActivitySection({
  customerId,
}: {
  customerId: number
}) {
  const t = useMessages(activityMessages)

  return (
    <ActivityTable
      scope={{ customerId }}
      toolbar={false}
      urlPrefix="act"
      empty={{ title: t.customer.empty, description: t.customer.emptyHint }}
    />
  )
}
