import { ServerIcon } from "lucide-react"

import { EditSidePeek } from "@/components/shared/edit-side-peek"
import { FormSection } from "@/components/shared/form-section"
import { useMessages } from "@/i18n"
import { hasAddress, projectName } from "@/lib/project-name"

import { useUpdateSubscription } from "../hooks/use-update-subscription"
import { toEditedSubscription } from "../lib/subscription-form"
import { isOwn } from "../lib/record-tabs"
import { subscriptionsMessages } from "../messages"
import type { Subscription } from "../types"
import {
  OwnerFields,
  ProjectNameField,
  TermFields,
} from "./subscription-form-fields"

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
        ...toEditedSubscription(form),
        id: subscription?.id ?? 0,
      })}
      icon={ServerIcon}
      title={
        subscription
          ? `${t.edit.title} · ${projectName(subscription)}`
          : t.edit.title
      }
    >
      {subscription ? (
        <>
          {isOwn(subscription) ? (
            <FormSection
              title={t.own.nameSection.title}
              description={t.own.nameSection.description}
            >
              <ProjectNameField
                value={subscription.name ?? undefined}
                required={!hasAddress(subscription.domain)}
                hint={
                  hasAddress(subscription.domain)
                    ? t.own.nameOptional(subscription.domain)
                    : undefined
                }
              />
            </FormSection>
          ) : null}
          <OwnerFields subscription={subscription} />
          <TermFields subscription={subscription} />
        </>
      ) : null}
    </EditSidePeek>
  )
}
