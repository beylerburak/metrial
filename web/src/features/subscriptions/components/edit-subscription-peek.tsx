import { ServerIcon } from "lucide-react"

import { EditSidePeek } from "@/components/shared/edit-side-peek"
import { useMessages } from "@/i18n"

import { useUpdateSubscription } from "../hooks/use-update-subscription"
import { toSubscriptionChanges } from "../lib/subscription-form"
import { subscriptionsMessages } from "../messages"
import type { Subscription } from "../types"
import { OwnerFields, TermFields } from "./subscription-form-fields"

/** Change customer, plan and term of `subscription`; closed while it is null. */
export function EditSubscriptionPeek({
  subscription,
  onClose,
}: {
  subscription: Subscription | null
  onClose: () => void
}) {
  const t = useMessages(subscriptionsMessages)
  const mutation = useUpdateSubscription()

  return (
    <EditSidePeek
      key={subscription?.id}
      open={subscription !== null}
      onOpenChange={(open) => !open && onClose()}
      mutation={mutation}
      toPayload={(form) => ({
        ...toSubscriptionChanges(form),
        id: subscription?.id ?? 0,
      })}
      icon={ServerIcon}
      title={
        subscription ? `${t.edit.title} · ${subscription.domain}` : t.edit.title
      }
    >
      {subscription ? (
        <>
          <OwnerFields subscription={subscription} />
          <TermFields subscription={subscription} />
        </>
      ) : null}
    </EditSidePeek>
  )
}
