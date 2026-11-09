import type { ReactNode } from "react"

/**
 * One block of the design-system gallery. `id` is the anchor the screenshot scripts use
 * (`#ds-<id>`), so keep it stable.
 */
export function GallerySection({
  id,
  title,
  children,
}: {
  id: string
  title: string
  children: ReactNode
}) {
  return (
    <section id={`ds-${id}`} className="stack gap-4 py-8">
      <h2 className="text-md font-medium text-foreground">{title}</h2>
      <div className="stack gap-6">{children}</div>
    </section>
  )
}

/** A labelled row of specimens. */
export function GalleryRow({
  label,
  children,
}: {
  label: string
  children: ReactNode
}) {
  return (
    <div className="grid grid-cols-[8rem_1fr] items-center gap-4">
      <p className="text-xs text-secondary uppercase">{label}</p>
      <div className="flex flex-wrap items-center gap-3">{children}</div>
    </div>
  )
}
