import type { ReactNode } from "react"

import { SectionHeader } from "@/components/shared/section-card"
import { FieldGroup } from "@/components/ui/field"

type FormSectionProps = {
  title: string
  description?: string
  children: ReactNode
}

/** Titled flat section: header, then the fields in one bordered container. */
export function FormSection({
  title,
  description,
  children,
}: FormSectionProps) {
  return (
    <section className="flex flex-col gap-3">
      <SectionHeader title={title} description={description} as="h3" />
      <div className="rounded-xl border border-gray-alpha-150 p-5">
        <FieldGroup>{children}</FieldGroup>
      </div>
    </section>
  )
}
