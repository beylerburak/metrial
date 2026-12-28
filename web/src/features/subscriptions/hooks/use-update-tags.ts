import { useMessages } from "@/i18n"
import { useRecordMutation } from "@/lib/use-record-mutation"
import { projectName } from "@/lib/project-name"

import { updateSubscriptionTags } from "../api"
import { subscriptionsMessages } from "../messages"

/** Replaces a subscription's tags; the list, the detail page and the activity log refresh. */
export function useUpdateTags() {
  const { tags: t } = useMessages(subscriptionsMessages)

  return useRecordMutation({
    mutationFn: ({ id, tags }: { id: number; tags: string[] }) =>
      updateSubscriptionTags(id, tags),
    invalidate: [[]],
    successMessage: (subscription) => t.saved(projectName(subscription)),
  })
}
