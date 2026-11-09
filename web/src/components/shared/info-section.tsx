import type { ReactNode } from "react"

import { SectionCard } from "@/components/shared/section-card"

type InfoSectionProps = {
  title: string
  description?: string
  actions?: ReactNode
  children: ReactNode
}

/** Read-only sibling of FormSection: flat section whose label/value rows share one bordered container. */
export function InfoSection({
  title,
  description,
  actions,
  children,
}: InfoSectionProps) {
  return (
    <SectionCard title={title} description={description} actions={actions}>
      {children}
    </SectionCard>
  )
}

/** One label/value line; `action` sits at the end (e.g. a copy button). */
export function InfoRow({
  label,
  action,
  children,
}: {
  label: string
  action?: ReactNode
  children: ReactNode
}) {
  return (
    <div className="flex min-h-12 flex-wrap items-center gap-x-6 gap-y-1 px-4 py-3 text-sm">
      <dt className="w-full shrink-0 text-secondary sm:w-40">{label}</dt>
      <dd className="flex min-w-0 flex-1 items-center gap-2">
        <div className="min-w-0 break-all">{children}</div>
        {action}
      </dd>
    </div>
  )
}
