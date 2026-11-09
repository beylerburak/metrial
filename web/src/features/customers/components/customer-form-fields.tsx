import { FormSection } from "@/components/shared/form-section"
import { Field, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { Textarea } from "@/components/ui/textarea"
import { useMessages } from "@/i18n"

import { customersMessages } from "../messages"
import type { Customer } from "../types"

/** Fields of the create and edit side peeks; prefilled with `customer` when editing. */
export function CustomerFormFields({ customer }: { customer?: Customer }) {
  const f = useMessages(customersMessages).form

  return (
    <>
      <FormSection title={f.section.title} description={f.section.description}>
        <Field>
          <FieldLabel htmlFor="name">{f.name}</FieldLabel>
          <Input
            id="name"
            name="name"
            defaultValue={customer?.name}
            required
            autoFocus
          />
        </Field>
        <Field>
          <FieldLabel htmlFor="email">{f.email}</FieldLabel>
          <Input
            id="email"
            name="email"
            type="email"
            placeholder={f.emailPlaceholder}
            defaultValue={customer?.email}
            required
          />
        </Field>
      </FormSection>
      <FormSection
        title={f.extraSection.title}
        description={f.extraSection.description}
      >
        <div className="grid gap-4 sm:grid-cols-2">
          <Field>
            <FieldLabel htmlFor="company">{f.company}</FieldLabel>
            <Input
              id="company"
              name="company"
              defaultValue={customer?.company ?? ""}
            />
          </Field>
          <Field>
            <FieldLabel htmlFor="phone">{f.phone}</FieldLabel>
            <Input
              id="phone"
              name="phone"
              type="tel"
              placeholder={f.phonePlaceholder}
              defaultValue={customer?.phone ?? ""}
            />
          </Field>
        </div>
        <Field>
          <FieldLabel htmlFor="notes">{f.notes}</FieldLabel>
          <Textarea
            id="notes"
            name="notes"
            rows={3}
            placeholder={f.notesPlaceholder}
            defaultValue={customer?.notes ?? ""}
          />
        </Field>
      </FormSection>
    </>
  )
}
