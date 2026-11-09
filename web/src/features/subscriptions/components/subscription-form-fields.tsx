import { FormSection } from "@/components/shared/form-section"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { useCustomers } from "@/features/customers"
import { usePlans } from "@/features/plans"
import { useMessages } from "@/i18n"
import { todayString } from "@/lib/dates"

import { subscriptionsMessages } from "../messages"
import type { Subscription } from "../types"
import { EntitySelect } from "./entity-select"

type Props = { subscription?: Subscription }

type OwnerProps = Props & {
  /** Preselected customer for a new subscription (opened from the customer page). */
  customerId?: number
}

/** Customer (or the platform) and plan pickers, shared by the create and edit side peeks. */
export function OwnerFields({ subscription, customerId }: OwnerProps) {
  const customers = useCustomers()
  const plans = usePlans()
  const t = useMessages(subscriptionsMessages)
  const f = t.form
  // Edit: the current owner (null = platform). New: the preselected customer, else the
  // platform when there are no customers yet, else nothing (the admin picks).
  const customerDefault = subscription
    ? subscription.customer_id
    : (customerId ??
      (customers.data && customers.data.length === 0 ? null : undefined))

  return (
    <FormSection
      title={f.ownerSection.title}
      description={f.ownerSection.description}
    >
      <EntitySelect
        name="customer_id"
        label={f.customer}
        placeholder={f.customerPlaceholder}
        noneOption={f.noCustomer}
        hint={f.customerHint}
        defaultValue={customerDefault}
        options={customers.data?.map((c) => ({
          id: c.id,
          label: `${c.name} · ${c.email}`,
        }))}
      />
      <EntitySelect
        name="plan_id"
        label={f.plan}
        placeholder={f.planPlaceholder}
        emptyHint={f.planEmpty}
        defaultValue={subscription?.plan_id}
        hint={subscription ? t.edit.phpHint : undefined}
        options={plans.data?.map((p) => ({
          id: p.id,
          label: `${p.name} · PHP ${p.php_version}`,
        }))}
      />
    </FormSection>
  )
}

/** Start and (optional) last day of the term. */
export function TermFields({ subscription }: Props) {
  const f = useMessages(subscriptionsMessages).form

  return (
    <FormSection
      title={f.termSection.title}
      description={f.termSection.description}
    >
      <div className="grid gap-4 sm:grid-cols-2">
        <Field>
          <FieldLabel htmlFor="starts_at">{f.startsAt}</FieldLabel>
          <Input
            id="starts_at"
            name="starts_at"
            type="date"
            required
            defaultValue={subscription?.starts_at ?? todayString()}
          />
        </Field>
        <Field>
          <FieldLabel htmlFor="ends_at">{f.endsAt}</FieldLabel>
          <Input
            id="ends_at"
            name="ends_at"
            type="date"
            defaultValue={subscription?.ends_at ?? ""}
          />
          <FieldDescription>{f.endsHint}</FieldDescription>
        </Field>
      </div>
    </FormSection>
  )
}
