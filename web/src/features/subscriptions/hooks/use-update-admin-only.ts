import { useMessages } from "@/i18n"
import { useRecordMutation } from "@/lib/use-record-mutation"
import { projectName } from "@/lib/project-name"

import { updateSubscriptionAdminOnly } from "../api"
import { subscriptionsMessages } from "../messages"

/** Hides a project from staff or shows it again. */
export function useUpdateAdminOnly() {
  const { adminOnly: t } = useMessages(subscriptionsMessages)

  return useRecordMutation({
    mutationFn: ({
      id,
      enabled,
      confirm,
    }: {
      id: number
      enabled: boolean
      confirm: boolean
    }) => updateSubscriptionAdminOnly(id, enabled, confirm),
    invalidate: [[]],
    successMessage: (subscription) =>
      subscription.admin_only
        ? t.hidden(projectName(subscription))
        : t.shown(projectName(subscription)),
  })
}
