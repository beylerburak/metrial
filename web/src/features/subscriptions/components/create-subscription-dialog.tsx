import { ServerIcon } from "lucide-react"
import type { ReactNode } from "react"

import { CreateSidePeek } from "@/components/shared/create-side-peek"
import { FormSection } from "@/components/shared/form-section"
import { useMessages } from "@/i18n"

import { useCreateSubscription } from "../hooks/use-create-subscription"
import { toNewSubscription } from "../lib/subscription-form"
import { subscriptionsMessages } from "../messages"
import {
  DomainField,
  OwnerFields,
  PhpField,
  TermFields,
} from "./subscription-form-fields"

/**
 * "Add subscription" side peek; `customerId` preselects the owner (customer page), `trigger`
 * replaces the "+ Add subscription" button.
 */
export function CreateSubscriptionDialog({
  customerId,
  triggerLabel,
  trigger,
}: {
  customerId?: number
  triggerLabel?: string
  trigger?: ReactNode
} = {}) {
  const mutation = useCreateSubscription()
  const t = useMessages(subscriptionsMessages)
  const f = t.form

  return (
    <CreateSidePeek
      mutation={mutation}
      toPayload={toNewSubscription}
      icon={ServerIcon}
      triggerLabel={triggerLabel ?? t.add}
      title={f.title}
      submitLabel={f.submit}
      duplicateMessage={f.duplicate}
      trigger={trigger}
    >
      <FormSection
        title={f.domainSection.title}
        description={f.domainSection.description}
      >
        <DomainField />
      </FormSection>
      <OwnerFields customerId={customerId} />
      <TermFields />
      <FormSection
        title={f.hostingSection.title}
        description={f.hostingSection.description}
      >
        <PhpField hint={f.phpHint} />
      </FormSection>
    </CreateSidePeek>
  )
}
