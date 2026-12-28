import { readInt, readString } from "@/lib/form-data"

import type {
  NewSubscription,
  OwnProjectInput,
  ProjectKind,
  SubscriptionChanges,
} from "../types"

/** Form value of a picker's "none" option (Radix items can't have an empty value). */
export const NONE_VALUE = "none"

function readEntity(form: FormData, name: string): number | null {
  return readString(form, name) === NONE_VALUE ? null : readInt(form, name)
}

/**
 * Owner, plan and term from the shared form fields. "No customer" and "no plan" are null; an
 * empty end date means no end.
 */
export function toSubscriptionChanges(
  form: FormData
): Required<Omit<SubscriptionChanges, "name">> {
  return {
    customer_id: readEntity(form, "customer_id"),
    plan_id: readEntity(form, "plan_id"),
    starts_at: readString(form, "starts_at"),
    ends_at: readString(form, "ends_at") || null,
  }
}

/** The edit form: an own project's name comes along (empty = it goes by its domain). */
export function toEditedSubscription(form: FormData): SubscriptionChanges {
  const changes = toSubscriptionChanges(form)
  return changes.customer_id === null && form.has("name")
    ? { ...changes, name: readString(form, "name") || null }
    : changes
}

export function toNewSubscription(form: FormData): NewSubscription {
  return {
    ...toSubscriptionChanges(form),
    domain: readString(form, "domain"),
    // An unchecked switch is absent from FormData.
    php_enabled: form.has("php_enabled"),
  }
}

export function toOwnProject(form: FormData): OwnProjectInput {
  const url = readString(form, "git_url")
  return {
    name: readString(form, "name"),
    domain: readString(form, "domain"),
    admin_only: form.has("admin_only") ? true : undefined,
    kind: readString(form, "kind") as ProjectKind,
    git: url
      ? { url, branch: readString(form, "git_branch") || undefined }
      : null,
  }
}
