import type { ReactNode } from "react"

import { usePageCrumb, usePageTitleRef } from "@/lib/page-crumb"
import { cn } from "@/lib/utils"

type PageProps = {
  title: ReactNode
  /** Muted line (at most two) under the title: what the page is, or a detail page's meta line. */
  description?: ReactNode
  /** Badges or a status next to the title. */
  badges?: ReactNode
  /**
   * Link back to the parent list, shown above the title. The header breadcrumb already links to
   * the parent, so new pages should not need it.
   */
  back?: ReactNode
  /** Header buttons, right-aligned, default `md` size: outline secondary actions, one primary. */
  actions?: ReactNode
  /** Page tabs (`<Tabs variant="underlined">` list) in the header, under the title, on its bottom border. */
  tabs?: ReactNode
  /**
   * The page's name in the header breadcrumb ("Tools & Settings › API tokens"). Defaults to
   * `title` when it is a string.
   */
  crumb?: string
  /** Narrower content column (settings forms): 720px instead of 1152px. */
  width?: "default" | "narrow"
  className?: string
  children: ReactNode
}

/**
 * Page frame (docs/ui.md, "Page"):
 *
 * - a top gap that grows with the viewport (20px → 40px),
 * - a header (max-w-6xl, bottom border, 16px to the content): title `text-2xl font-medium`,
 *   optional badges, muted description, actions on the right, optional tabs row,
 * - content (max-w-6xl, 32px bottom padding). Children are stacked 32px apart.
 *
 * 20px side padding (`px-5`); the shell's sticky header sits above.
 */
export function Page({
  title,
  description,
  badges,
  back,
  actions,
  tabs,
  crumb,
  width = "default",
  className,
  children,
}: PageProps) {
  usePageCrumb(crumb ?? (typeof title === "string" ? title : undefined))
  const titleRef = usePageTitleRef()
  return (
    <div className={cn("stack w-full px-5", className)}>
      <div
        className="relative max-h-10 min-h-[20px] w-full overflow-hidden"
        aria-hidden
      >
        <div className="relative w-full pb-0 xl:pb-[calc(50%-576px)]" />
      </div>
      <header className="mx-auto mb-4 flex w-full max-w-6xl items-center justify-between gap-4 border-b">
        <div className="w-full">
          <div className="w-full pb-4">
            {back ? <div className="mb-2">{back}</div> : null}
            <div className="flex min-h-9 w-full flex-wrap items-center justify-between gap-x-4 gap-y-3">
              <div className="min-w-0 flex-[1_1_20rem]">
                <div className="flex flex-wrap items-center gap-3">
                  <h1
                    ref={titleRef}
                    data-testid="page-title"
                    className="font-heading text-2xl font-medium tracking-[-0.01em] text-foreground"
                  >
                    {title}
                  </h1>
                  {badges ? (
                    <div className="flex items-center gap-2">{badges}</div>
                  ) : null}
                </div>
                {description ? (
                  <p className="mt-1 line-clamp-2 text-sm font-normal text-secondary">
                    {description}
                  </p>
                ) : null}
              </div>
              {actions ? (
                <div className="ml-auto flex max-w-full shrink-0 flex-wrap items-center justify-end gap-1.5 sm:gap-2">
                  {actions}
                </div>
              ) : null}
            </div>
          </div>
          {tabs ? (
            <div className="-mt-2 flex w-full items-center justify-between">
              <div className="w-full [&_[role=tablist]]:-mb-px [&_[role=tablist]]:border-none [&_[role=tablist]]:shadow-none">
                {tabs}
              </div>
            </div>
          ) : null}
        </div>
      </header>
      <main
        className={cn(
          "relative mx-auto w-full flex-[1_1_0] pb-8",
          width === "narrow" ? "max-w-[720px]" : "max-w-6xl"
        )}
      >
        <div className="stack gap-8">{children}</div>
      </main>
    </div>
  )
}

/** Muted note at the end of a page. */
export function PageFootnote({
  className,
  children,
}: {
  className?: string
  children: ReactNode
}) {
  return (
    <p className={cn("text-sm font-normal text-secondary", className)}>
      {children}
    </p>
  )
}

/** Inline link inside muted text (footnotes, descriptions): foreground, underlined. */
export const inlineLinkClass =
  "font-medium text-foreground underline decoration-gray-400 underline-offset-2 outline-gray-alpha-900 hover:decoration-gray-800"
