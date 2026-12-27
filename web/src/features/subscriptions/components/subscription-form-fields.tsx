import { FormSection } from "@/components/shared/form-section"
import { DatePicker } from "@/components/ui/date-picker"
import { useState } from "react"

import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { Switch } from "@/components/ui/switch"
import { useCustomers } from "@/features/customers"
import { usePlans } from "@/features/plans"
import { useMessages } from "@/i18n"
import { todayString } from "@/lib/dates"

import { NONE_VALUE } from "../lib/subscription-form"
import { subscriptionsMessages } from "../messages"
import type { Subscription } from "../types"
import { EntitySelect } from "./entity-select"

type Props = { subscription?: Subscription }

type OwnerProps = Props & {
  /** Preselected customer for a new subscription (opened from the customer page). */
  customerId?: number
}

/** The main domain of a new project. */
export function DomainField() {
  const f = useMessages(subscriptionsMessages).form
  return (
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
  )
}

export function PhpField({ hint }: { hint: string }) {
  const f = useMessages(subscriptionsMessages).form
  return (
    <Field
      orientation="horizontal"
      className="items-center justify-between gap-6"
    >
      <div className="flex flex-col gap-1">
        <FieldLabel htmlFor="php_enabled">{f.php}</FieldLabel>
        <FieldDescription>{hint}</FieldDescription>
      </div>
      <Switch id="php_enabled" name="php_enabled" defaultChecked />
    </Field>
  )
}

/**
 * Customer and plan pickers, shared by the create and edit side peeks. "No plan" is offered only
 * without a customer: a customer's project always needs one.
 */
export function OwnerFields({ subscription, customerId }: OwnerProps) {
  const customers = useCustomers()
  const plans = usePlans()
  const t = useMessages(subscriptionsMessages)
  const f = t.form
  const [pickedCustomer, setCustomer] = useState<string>()
  const [pickedPlan, setPlan] = useState<string>()
  // Edit: the current owner (null = no customer). New: the preselected customer, else none when
  // there are no customers yet, else nothing (the admin picks).
  const customerDefault = subscription
    ? subscription.customer_id
    : (customerId ??
      (customers.data && customers.data.length === 0 ? null : undefined))
  const text = (id: number | null | undefined) =>
    id === undefined ? "" : id === null ? NONE_VALUE : String(id)
  const customer = pickedCustomer ?? text(customerDefault)
  const planOptional = customer === NONE_VALUE
  const chosenPlan = pickedPlan ?? text(subscription?.plan_id)
  const plan = !planOptional && chosenPlan === NONE_VALUE ? "" : chosenPlan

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
        value={customer}
        onValueChange={setCustomer}
        options={customers.data?.map((c) => ({
          id: c.id,
          label: c.name,
          hint: c.email,
        }))}
      />
      <EntitySelect
        name="plan_id"
        label={f.plan}
        placeholder={f.planPlaceholder}
        emptyHint={f.planEmpty}
        noneOption={planOptional ? f.noPlan : undefined}
        value={plan}
        onValueChange={setPlan}
        hint={
          plan === NONE_VALUE
            ? f.noPlanHint
            : subscription
              ? t.edit.phpHint
              : undefined
        }
        options={plans.data?.map((p) => ({
          id: p.id,
          label: p.name,
          hint: `PHP ${p.php_version}`,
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
          <DatePicker
            id="starts_at"
            name="starts_at"
            required
            defaultValue={subscription?.starts_at ?? todayString()}
          />
        </Field>
        <Field>
          <FieldLabel htmlFor="ends_at">{f.endsAt}</FieldLabel>
          <DatePicker
            id="ends_at"
            name="ends_at"
            defaultValue={subscription?.ends_at ?? ""}
          />
          <FieldDescription>{f.endsHint}</FieldDescription>
        </Field>
      </div>
    </FormSection>
  )
}
