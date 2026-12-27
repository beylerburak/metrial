import { useMessages } from "@/i18n"
import { useRecordMutation } from "@/lib/use-record-mutation"

import { updateLimits } from "../api"
import { subscriptionsMessages } from "../messages"
import type { OwnLimits } from "../types"

/** Changes a project's own limits; the list, the detail page and the activity log refresh. */
export function useUpdateLimits() {
  const { limits: t } = useMessages(subscriptionsMessages)

  return useRecordMutation({
    mutationFn: ({
      id,
      changes,
    }: {
      id: number
      changes: Partial<OwnLimits>
    }) => updateLimits(id, changes),
    invalidate: [[]],
    successMessage: (project) => t.saved(project.domain),
  })
}
