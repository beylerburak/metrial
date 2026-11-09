import type { ReactNode } from "react"

import { cn } from "@/lib/utils"

/**
 * Settings list: rows divided by `divide-gray-100`,
 * no outer border. Put SettingsRow children in it.
 */
export function SettingsRows({
  className,
  children,
}: {
  className?: string
  children: ReactNode
}) {
  return (
    <div className={cn("flex flex-col divide-y divide-gray-100", className)}>
      {children}
    </div>
  )
}

/**
 * One setting: title (`text-md font-medium`) with its current value or a one-line description
 * under it (`text-[13px] leading-[18px] text-secondary`) on the left, the action on the right (one outline button,
 * default size, e.g. "Change"; a Switch for on/off settings; a few buttons in a `flex gap-2`).
 */
export function SettingsRow({
  title,
  description,
  action,
  className,
  children,
}: {
  title: ReactNode
  /** Current value or one-line explanation. */
  description?: ReactNode
  action?: ReactNode
  className?: string
  /** Extra content under the text (a list, an inline form). */
  children?: ReactNode
}) {
  return (
    <section
      className={cn(
        "relative flex flex-wrap items-center justify-between gap-3 py-4",
        className
      )}
    >
      <div className="flex min-w-0 flex-[1_1_16rem] flex-col">
        <p className="text-md font-medium text-foreground">{title}</p>
        {description ? (
          <div className="text-[13px] leading-[18px] font-normal break-words text-secondary">
            {description}
          </div>
        ) : null}
        {children}
      </div>
      {action ? (
        <div className="flex shrink-0 items-center gap-2">{action}</div>
      ) : null}
    </section>
  )
}
