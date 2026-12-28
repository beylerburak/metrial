import type { ReactNode } from "react"

import { cn } from "@/lib/utils"

type SectionCardProps = {
  title: string
  description?: string
  /** Buttons at the end of the header (default `md` size). */
  actions?: ReactNode
  /** Element holding the rows: `dl` for label/value rows, `ul` for lists. */
  as?: "dl" | "ul" | "div"
  /**
   * How the rows sit:
   * - `bordered` (default): one `rounded-xl` bordered container of divided rows,
   * - `flat`: divided rows straight on the page (settings; use with SettingsRow),
   * - `bare`: no container at all (tables, which sit on the page).
   */
  variant?: "bordered" | "flat" | "bare"
  /** @deprecated use `variant="bare"`. */
  bare?: boolean
  className?: string
  children: ReactNode
}

/**
 * Section: header (title `text-md font-medium`, muted description, actions) 12px above its
 * content. Sections are spaced 32px apart by the Page.
 */
export function SectionCard({
  title,
  description,
  actions,
  as: Rows = "dl",
  variant = "bordered",
  bare = false,
  className,
  children,
}: SectionCardProps) {
  const kind = bare ? "bare" : variant
  return (
    <section className={cn("flex min-w-0 flex-col gap-3", className)}>
      <SectionHeader
        title={title}
        description={description}
        actions={actions}
      />
      <Rows
        className={cn(
          "m-0 list-none p-0",
          kind === "bordered" &&
            "divide-y divide-gray-alpha-150 rounded-xl border border-gray-alpha-150",
          kind === "flat" && "divide-y divide-gray-100"
        )}
      >
        {children}
      </Rows>
    </section>
  )
}

/** Helper line under a section title: 13px/18px, secondary. */
export function SectionDescription({ children }: { children: ReactNode }) {
  return (
    <p className="text-[13px] leading-[18px] font-normal text-secondary">
      {children}
    </p>
  )
}

/** Title, description and actions row of a section (also usable on its own). */
export function SectionHeader({
  title,
  description,
  actions,
  as: Heading = "h2",
}: {
  title: ReactNode
  description?: ReactNode
  actions?: ReactNode
  as?: "h2" | "h3"
}) {
  return (
    <header className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2">
      <div className="flex min-w-0 flex-1 basis-64 flex-col">
        <Heading className="text-md font-medium text-foreground">
          {title}
        </Heading>
        {description ? (
          <SectionDescription>{description}</SectionDescription>
        ) : null}
      </div>
      {actions ? (
        <div className="flex shrink-0 items-center gap-2">{actions}</div>
      ) : null}
    </header>
  )
}
