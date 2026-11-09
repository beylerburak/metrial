import { ServerIcon } from "lucide-react"
import type { ReactNode } from "react"

import { CreateSidePeek } from "@/components/shared/create-side-peek"
import { FormSection } from "@/components/shared/form-section"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { Switch } from "@/components/ui/switch"
import { useMessages } from "@/i18n"

import { useCreateSubscription } from "../hooks/use-create-subscription"
import { toNewSubscription } from "../lib/subscription-form"
import { subscriptionsMessages } from "../messages"
import { OwnerFields, TermFields } from "./subscription-form-fields"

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
        <Field>
          <FieldLabel htmlFor="domain">{f.domain}</FieldLabel>
          <Input
            id="domain"
            name="domain"
            placeholder={f.domainPlaceholder}
            required
            autoFocus
          />
          <FieldDescription>{f.domainHint}</FieldDescription>
        </Field>
      </FormSection>
      <OwnerFields customerId={customerId} />
      <TermFields />
      <FormSection
        title={f.hostingSection.title}
        description={f.hostingSection.description}
      >
        <Field
          orientation="horizontal"
          className="items-center justify-between gap-6"
        >
          <div className="flex flex-col gap-1">
            <FieldLabel htmlFor="php_enabled">{f.php}</FieldLabel>
            <FieldDescription>{f.phpHint}</FieldDescription>
          </div>
          <Switch id="php_enabled" name="php_enabled" defaultChecked />
        </Field>
      </FormSection>
    </CreateSidePeek>
  )
}
