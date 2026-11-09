import { PencilIcon } from "lucide-react"

import { MetadataSection } from "@/components/shared/metadata-grid"
import { inlineLinkClass } from "@/components/shared/page"
import { Button } from "@/components/ui/button"
import { commonMessages, useMessages } from "@/i18n"
import { useFormatters } from "@/lib/use-formatters"

import { useCustomerLogins } from "../hooks/use-logins"
import { customersMessages } from "../messages"
import type { Customer, CustomerLogin } from "../types"

type LoginState = "none" | "active" | "invited" | "disabled"

/** Best state among the customer's logins: someone can sign in > invite pending > all disabled. */
function loginState(logins: CustomerLogin[]): LoginState {
  if (logins.length === 0) return "none"
  if (logins.some((l) => !l.disabled && l.has_password)) return "active"
  if (logins.some((l) => !l.disabled)) return "invited"
  return "disabled"
}

/** The customer's own details as a read-only key/value grid with one Edit action. */
export function CustomerSummary({
  customer,
  onEdit,
}: {
  customer: Customer
  onEdit: () => void
}) {
  const t = useMessages(customersMessages).detail
  const common = useMessages(commonMessages)
  const { formatDate } = useFormatters()
  const logins = useCustomerLogins(customer.id)
  const c = t.contact
  const orNone = (value: string | null) =>
    value ? value : <span className="text-subtle">{c.none}</span>

  return (
    <MetadataSection
      title={c.title}
      actions={
        <Button variant="outline" onClick={onEdit}>
          <PencilIcon strokeWidth={1.5} />
          {common.edit}
        </Button>
      }
      items={[
        {
          label: c.email,
          value: (
            <a href={`mailto:${customer.email}`} className={inlineLinkClass}>
              {customer.email}
            </a>
          ),
        },
        {
          label: c.phone,
          value: customer.phone ? (
            <a
              href={`tel:${customer.phone.replace(/\s+/g, "")}`}
              className="tabular-nums underline-offset-2 hover:underline"
            >
              {customer.phone}
            </a>
          ) : (
            orNone(null)
          ),
        },
        { label: c.company, value: orNone(customer.company) },
        {
          label: t.summary.login,
          value: logins.data
            ? t.summary.loginStates[loginState(logins.data)]
            : "–",
        },
        { label: t.summary.added, value: formatDate(customer.created_at) },
        {
          label: c.notes,
          wide: true,
          value: (
            <span className="whitespace-pre-wrap">
              {orNone(customer.notes)}
            </span>
          ),
        },
      ]}
    />
  )
}
