import { readInt, readString } from "@/lib/form-data"

import type { NewSubscription, SubscriptionChanges } from "../types"

/** Form value of a picker's "none" option (Radix items can't have an empty value). */
export const NONE_VALUE = "none"

/**
 * Owner, plan and term from the shared form fields. The "no customer" option means a
 * platform-owned subscription (`customer_id: null`); an empty end date means no end.
 */
export function toSubscriptionChanges(
  form: FormData
): Required<SubscriptionChanges> {
  return {
    customer_id:
      readString(form, "customer_id") === NONE_VALUE
        ? null
        : readInt(form, "customer_id"),
    plan_id: readInt(form, "plan_id"),
    starts_at: readString(form, "starts_at"),
    ends_at: readString(form, "ends_at") || null,
  }
}

export function toNewSubscription(form: FormData): NewSubscription {
  return {
    ...toSubscriptionChanges(form),
    domain: readString(form, "domain"),
    // An unchecked switch is absent from FormData.
    php_enabled: form.has("php_enabled"),
  }
}
