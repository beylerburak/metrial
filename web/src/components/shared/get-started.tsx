import { CheckIcon, ChevronRightIcon, CircleHelpIcon } from "lucide-react"
import type { ReactNode } from "react"

import { usePageCrumb } from "@/lib/page-crumb"
import { cn } from "@/lib/utils"

/**
 * "Get started" section: a centred `max-w-4xl` section with a large
 * light title, a `text-md` muted lead, an optional action at the title's right ("Skip to
 * dashboard", outline md), then content (steps, status bar). It is a whole page: it brings
 * the page frame (`px-5`, `main max-w-6xl pb-8`) and sets the header breadcrumb to `crumb`.
 */
export function GetStarted({
  title,
  lead,
  action,
  crumb,
  children,
}: {
  title: ReactNode
  lead?: ReactNode
  action?: ReactNode
  /** Header breadcrumb name of the page. */
  crumb?: string
  children: ReactNode
}) {
  usePageCrumb(crumb)
  return (
    <div className="stack w-full px-5">
      <main className="relative mx-auto w-full max-w-6xl flex-[1_1_0] pb-8">
        <section className="mx-auto stack w-full max-w-4xl animate-in pt-4 duration-300 fade-in slide-in-from-bottom-2 md:pt-14">
          <div className="flex flex-wrap items-center justify-between gap-4">
            <h1
              data-testid="page-title"
              className="text-[34px] leading-[1.1] font-light tracking-[-0.025em] text-foreground md:text-[44px]"
            >
              {title}
            </h1>
            {action}
          </div>
          {lead ? (
            <p className="mt-3 max-w-[640px] text-md font-normal text-secondary">
              {lead}
            </p>
          ) : null}
          {children}
        </section>
      </main>
    </div>
  )
}

/** Numbered steps (`grid-cols-[24px_1fr]`), the onboarding list. */
export function Steps({
  children,
  className,
}: {
  children: ReactNode
  /** Replaces the page spacing (`gap-y-7 pt-7`), e.g. for a list inside a tile. */
  className?: string
}) {
  return (
    <ol
      className={cn(
        "grid grid-cols-[24px_1fr] gap-x-4 text-sm leading-normal",
        className ?? "gap-y-7 pt-7"
      )}
    >
      {children}
    </ol>
  )
}

/**
 * One step: a 24px round marker (chevron, or a check when `done`), a semibold title, a muted
 * description and an optional action under it.
 */
export function Step({
  title,
  description,
  done = false,
  unknown = false,
  action,
}: {
  title: ReactNode
  description?: ReactNode
  done?: boolean
  /** Not known (nothing to tell): a muted question mark. */
  unknown?: boolean
  action?: ReactNode
}) {
  const Marker = done ? CheckIcon : unknown ? CircleHelpIcon : ChevronRightIcon
  return (
    <li className="contents">
      <span
        className={cn(
          "flex size-6 shrink-0 items-center justify-center rounded-full border",
          done
            ? "border-foreground bg-foreground text-background"
            : "border-gray-alpha-200 bg-gray-alpha-100 text-secondary"
        )}
      >
        <Marker aria-hidden strokeWidth={1.5} className="size-3.5" />
      </span>
      <div className="stack min-w-0 gap-1.5">
        <p
          className={cn(
            "pt-0.5 text-sm font-semibold",
            done ? "text-secondary line-through" : "text-foreground"
          )}
        >
          {title}
        </p>
        {description ? (
          <p className="text-sm font-normal text-secondary">{description}</p>
        ) : null}
        {action ? <div className="mt-1.5 flex gap-2">{action}</div> : null}
      </div>
    </li>
  )
}

/**
 * Status line: `rounded-[10px] border
 * bg-gray-alpha-50 px-4 py-3`, a pinging dot, 13px muted text and an optional link on the right.
 */
export function StatusBar({
  live = true,
  children,
  link,
  className,
}: {
  /** Pinging dot; false shows a still dot. */
  live?: boolean
  children: ReactNode
  link?: ReactNode
  className?: string
}) {
  return (
    <div
      className={cn(
        "flex flex-wrap items-center gap-3 rounded-[10px] border border-gray-alpha-200 bg-gray-alpha-50 px-4 py-3",
        className
      )}
    >
      <span className="relative size-2 shrink-0" aria-hidden>
        {live ? (
          <span className="absolute inset-0 animate-ping rounded-full bg-foreground opacity-60" />
        ) : null}
        <span className="absolute inset-0 rounded-full bg-foreground" />
      </span>
      <p className="text-xm font-normal text-secondary">{children}</p>
      {link ? (
        <span className="ml-auto text-[13px] font-normal text-subtle [&_a]:underline [&_a]:decoration-gray-400 [&_a]:underline-offset-2 [&_a:hover]:decoration-gray-800">
          {link}
        </span>
      ) : null}
    </div>
  )
}
