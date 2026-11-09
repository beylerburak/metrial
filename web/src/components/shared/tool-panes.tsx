import type { ReactNode } from "react"

import { cn } from "@/lib/utils"

/**
 * Two-pane tool: the left pane holds the inputs (bars at the top, a scrolling body, a footer with the run button), the right pane the
 * result (a toolbar, the output, optionally a response pane). Panes are divided by
 * `border-gray-alpha-100` hairlines. Inside a page it sits in one `rounded-xl border` frame.
 *
 * `single` drops the left pane (terminal, editor: the whole frame is the result).
 */
export function ToolPanes({
  left,
  right,
  children,
  className,
  height = "h-[min(720px,calc(100dvh-18rem))]",
}: {
  left?: ReactNode
  /**
   * Optional result pane on the right of `children` (file manager: the list stays in place
   * and the editor opens next to it). `children` keeps its position, so its state survives.
   */
  right?: ReactNode
  children: ReactNode
  className?: string
  /** Frame height; the panes scroll inside it. */
  height?: string
}) {
  return (
    <div
      className={cn(
        "grid min-h-96 w-full overflow-hidden rounded-xl border bg-background",
        left
          ? "grid-cols-1 lg:grid-cols-[minmax(320px,min(38%,480px))_minmax(0,1fr)]"
          : right
            ? "grid-cols-1 lg:grid-cols-[minmax(360px,min(40%,520px))_minmax(0,1fr)]"
            : "grid-cols-1",
        height,
        className
      )}
    >
      {left ? (
        <div className="stack min-h-0 border-b border-gray-alpha-100 lg:border-r lg:border-b-0">
          {left}
        </div>
      ) : null}
      <div
        className={cn(
          "stack min-h-0 overflow-hidden",
          right &&
            "border-b border-gray-alpha-100 max-lg:hidden lg:border-r lg:border-b-0"
        )}
      >
        {children}
      </div>
      {right ? (
        <div className="stack min-h-0 overflow-hidden">{right}</div>
      ) : null}
    </div>
  )
}

/** Bar at the top of a pane: `min-h-11 px-3 py-2 border-b`, title then controls. */
export function PaneBar({
  title,
  children,
  className,
}: {
  title?: ReactNode
  children?: ReactNode
  className?: string
}) {
  return (
    <div
      className={cn(
        "hstack min-h-11 shrink-0 items-center justify-between gap-3 border-b border-gray-alpha-100 px-3 py-2",
        className
      )}
    >
      {title !== undefined ? (
        <div className="hstack min-w-0 items-center gap-3 text-sm font-medium text-foreground">
          {title}
        </div>
      ) : null}
      {children ? (
        <div className="hstack min-w-0 items-center gap-2">{children}</div>
      ) : null}
    </div>
  )
}

/** Scrolling body of a pane. */
export function PaneBody({
  className,
  children,
}: {
  className?: string
  children: ReactNode
}) {
  return (
    <div className={cn("relative min-h-0 flex-1 overflow-y-auto", className)}>
      {children}
    </div>
  )
}

/** Footer of a pane: `px-3 py-2 border-t`, actions on the right (primary `sm`). */
export function PaneFooter({
  className,
  children,
}: {
  className?: string
  children: ReactNode
}) {
  return (
    <div
      className={cn(
        "hstack shrink-0 items-center justify-end gap-2 border-t border-gray-alpha-100 px-3 py-2",
        className
      )}
    >
      {children}
    </div>
  )
}

/** Muted centred line in an empty pane ("Run the request to see the response here."). */
export function PaneEmpty({
  className,
  children,
}: {
  className?: string
  children: ReactNode
}) {
  return (
    <div
      className={cn(
        "stack h-full min-h-48 items-center justify-center p-6 text-center",
        className
      )}
    >
      <p className="text-sm font-normal text-subtle">{children}</p>
    </div>
  )
}

/** Group header inside a pane body (`text-xm uppercase text-subtle`, a hairline above). */
export function PaneGroup({
  title,
  children,
}: {
  title: ReactNode
  children: ReactNode
}) {
  return (
    <div className="stack">
      <div className="-mx-3 mt-2 border-t border-gray-alpha-100 px-3 pt-3 pb-2">
        <span className="truncate text-xm font-medium tracking-wide text-subtle uppercase">
          {title}
        </span>
      </div>
      {children}
    </div>
  )
}

/** Parameter row in a pane body: label left, value or control right (`min-h-7 py-1`). */
export function PaneRow({
  label,
  children,
  muted = false,
}: {
  label: ReactNode
  children?: ReactNode
  /** Unset / optional rows are 75% opaque with a muted label. */
  muted?: boolean
}) {
  return (
    <div className={cn("stack py-1", muted && "opacity-75")}>
      <div className="hstack min-h-7 items-center justify-between gap-2">
        <span
          className={cn(
            "truncate text-sm font-normal",
            muted ? "text-secondary" : "text-foreground"
          )}
        >
          {label}
        </span>
        {children ? (
          <div className="hstack min-w-0 shrink-0 items-center justify-end gap-1.5 text-sm">
            {children}
          </div>
        ) : null}
      </div>
    </div>
  )
}

/** Read-only command chip with a copy button (`h-7 rounded-lg bg-gray-alpha-75`). */
export function CommandChip({
  children,
  action,
  className,
}: {
  children: ReactNode
  /** A 20px ghost copy button (`CopyButton size="icon-3xs"`). */
  action?: ReactNode
  className?: string
}) {
  return (
    <div
      className={cn(
        "hstack h-7 min-w-40 items-center gap-1 rounded-lg bg-gray-alpha-75 pr-1 pl-2.5",
        className
      )}
    >
      <p className="min-w-0 flex-1 truncate text-xm font-normal text-secondary">
        {children}
      </p>
      {action}
    </div>
  )
}
