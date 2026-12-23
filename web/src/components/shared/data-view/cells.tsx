import type { LucideIcon } from "lucide-react"
import { isValidElement, type ComponentProps, type ReactNode } from "react"

import { Button } from "@/components/ui/button"
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip"
import { useFormatters } from "@/lib/use-formatters"
import { cn } from "@/lib/utils"

/**
 * First cell of a row: optional 18px icon, a medium title and a muted second line,
 * e.g. a subscription's domain over "Customer · Plan".
 */
export function PrimaryCell({
  icon,
  media,
  iconClassName,
  title,
  subtitle,
  className,
}: {
  icon?: ReactNode | LucideIcon
  /** A drawn element in place of the icon (`SiteMark`). */
  media?: ReactNode
  /** Icon colour when it carries meaning (a severity); muted by default. */
  iconClassName?: string
  title: ReactNode
  subtitle?: ReactNode
  className?: string
}) {
  let iconNode: ReactNode = null
  if (icon) {
    const Icon = (isValidElement(icon) ? icon.type : icon) as LucideIcon
    iconNode = (
      <Icon
        aria-hidden
        strokeWidth={1.5}
        className={cn("size-[18px] shrink-0 text-secondary", iconClassName)}
      />
    )
  }
  return (
    <div className={cn("flex min-w-0 items-center gap-3", className)}>
      {media ?? iconNode}
      <div className="flex min-w-0 flex-col">
        <span className="truncate text-sm leading-[18px] font-medium text-foreground">
          {title}
        </span>
        {subtitle ? (
          <span className="truncate text-[13px] leading-[18px] font-normal text-secondary">
            {subtitle}
          </span>
        ) : null}
      </div>
    </div>
  )
}

/** Secondary value: muted text (also for "—", "Never"). */
export function MutedCell({
  children,
  mono,
  code,
  className,
}: {
  children: ReactNode
  /** Identifiers (users, hosts, ports, IDs, paths): UI font, tabular digits, a shade darker. */
  mono?: boolean
  /** Real code (cron expressions, DNS record values): Google Sans Code. */
  code?: boolean
  className?: string
}) {
  return (
    <span
      className={cn(
        "block truncate text-secondary",
        mono && "text-gray-alpha-700 tabular-nums",
        code && "font-mono text-[13px] text-gray-alpha-700",
        className
      )}
    >
      {children}
    </span>
  )
}

/** A date: short text, the full date and time in a tooltip. Empty values show `empty`. */
export function DateCell({
  value,
  relative,
  day,
  empty = "—",
}: {
  value: string | null | undefined
  /** "5 minutes ago" instead of the date. */
  relative?: boolean
  /** `value` is a calendar day (`YYYY-MM-DD`). */
  day?: boolean
  empty?: ReactNode
}) {
  const { formatDate, formatDay, formatDateTime, formatRelative } =
    useFormatters()
  if (!value) return <span className="text-secondary">{empty}</span>
  const short = day
    ? formatDay(value)
    : relative
      ? formatRelative(value)
      : formatDate(value)
  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <time dateTime={value} className="cursor-default whitespace-nowrap">
          {short}
        </time>
      </TooltipTrigger>
      <TooltipContent>
        {day ? formatDay(value) : formatDateTime(value)}
      </TooltipContent>
    </Tooltip>
  )
}

/**
 * Icon button in the row actions cell that only shows on row hover on wide screens
 * (e.g. "Edit", "Copy" next to the always visible "…").
 */
export function RowQuickAction({
  label,
  icon: Icon,
  className,
  ...props
}: Omit<ComponentProps<typeof Button>, "children"> & {
  label: string
  icon: LucideIcon
}) {
  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <Button
          variant="ghost"
          size="icon"
          aria-label={label}
          className={cn(
            "rounded-[10px] text-secondary hover:text-foreground lg:opacity-0 lg:group-focus-within/row:opacity-100 lg:group-hover/row:opacity-100",
            className
          )}
          {...props}
        >
          <Icon strokeWidth={1.5} className="size-[18px]" />
        </Button>
      </TooltipTrigger>
      <TooltipContent>{label}</TooltipContent>
    </Tooltip>
  )
}
