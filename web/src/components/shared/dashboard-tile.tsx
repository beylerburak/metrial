import type { LucideIcon } from "lucide-react"
import { ChevronRightIcon } from "lucide-react"
import type { ReactNode } from "react"
import { Link } from "react-router"

import {
  Collapsible,
  CollapsibleContent,
  CollapsibleTrigger,
} from "@/components/ui/collapsible"
import { Skeleton } from "@/components/ui/skeleton"
import { cn } from "@/lib/utils"

/**
 * Dashboard tiles:
 *
 * - `DashboardBackdrop`: the grey outer tile (`bg-gray-alpha-50 rounded-3xl p-2`) that groups
 *   solid tiles 8px apart,
 * - `DashboardTile`: a solid tile (`bg-background rounded-2xl p-5`, hairline shadow; a border in
 *   dark), with an optional `title`/`value` head (13px `text-subtle` label, `text-lg` value),
 * - `DashboardStat`: one figure (label + value + muted hint), optionally a link,
 * - `DashboardTileFooter`: the full-width footer row of a tile (icon tile, semibold title, muted
 *   description, right-hand slot), e.g. a billing-windows row.
 */
export function DashboardBackdrop({
  className,
  children,
}: {
  className?: string
  children: ReactNode
}) {
  return (
    <div
      data-dashboard-tile="backdrop"
      className="relative rounded-3xl bg-gray-alpha-50 p-2"
    >
      {/* `className` lays out the tiles (e.g. `grid sm:grid-cols-3`); default is a 8px stack. */}
      <div className={cn("flex w-full grow flex-col gap-2", className)}>
        {children}
      </div>
    </div>
  )
}

export function DashboardTile({
  title,
  label,
  value,
  hint,
  actions,
  className,
  children,
}: {
  /** 13px muted label at the top left. */
  title?: ReactNode
  /** Same as `title`. */
  label?: ReactNode
  /** Small muted text after the value (unit, delta). */
  hint?: ReactNode
  /** Figure under the title (`text-lg`). */
  value?: ReactNode
  /** Controls at the top right (`size="2xs"`/`xs` buttons). */
  actions?: ReactNode
  className?: string
  children?: ReactNode
}) {
  const heading = title ?? label
  return (
    <div
      data-dashboard-tile="solid"
      className={cn(
        "relative flex min-w-0 grow flex-col rounded-2xl border border-transparent bg-background p-5 shadow-[0_0_1.143px_0_rgba(0,0,0,0.40),0_2px_4px_0_rgba(0,0,0,0.04)] dark:border-gray-alpha-150",
        className
      )}
    >
      {heading || actions ? (
        <div
          className={cn(
            "flex items-start justify-between gap-4",
            children ? "mb-4" : null
          )}
        >
          <div className="flex min-w-0 flex-col items-start gap-1">
            {heading ? (
              <p className="text-[13px] font-medium text-subtle">{heading}</p>
            ) : null}
            {value !== undefined ? (
              <div className="flex items-baseline gap-1">
                <div className="text-lg font-medium text-foreground tabular-nums">
                  {value}
                </div>
                {hint ? (
                  <span className="text-xm text-secondary">{hint}</span>
                ) : null}
              </div>
            ) : null}
          </div>
          {actions ? (
            <div className="flex shrink-0 items-center gap-2">{actions}</div>
          ) : null}
        </div>
      ) : null}
      {children}
    </div>
  )
}

/**
 * One figure of a stat row (stat tab): 13px muted label, `text-lg` value,
 * optional status next to the value and a muted hint. `value` undefined shows a skeleton.
 */
export function DashboardStat({
  label,
  value,
  hint,
  status,
  icon: Icon,
  to,
  className,
}: {
  label: string
  value: ReactNode | undefined
  hint?: ReactNode
  /** Small badge next to the value. */
  status?: ReactNode
  icon?: LucideIcon
  /** Makes the whole stat a link. */
  to?: string
  className?: string
}) {
  const body = (
    <>
      <span className="flex w-full items-center justify-between gap-2">
        <span className="truncate text-[13px] font-medium text-subtle">
          {label}
        </span>
        {Icon ? (
          <Icon
            aria-hidden
            strokeWidth={1.5}
            className="size-4 shrink-0 text-subtle"
          />
        ) : null}
      </span>
      <span className="flex flex-wrap items-center gap-x-2 gap-y-1">
        {value === undefined ? (
          <Skeleton className="my-1 h-5 w-10" />
        ) : (
          <span className="text-lg font-medium text-foreground tabular-nums">
            {value}
          </span>
        )}
        {status}
      </span>
      <span className="min-h-4 truncate text-xs text-secondary">
        {hint ?? null}
      </span>
    </>
  )
  const base = cn(
    "flex min-w-0 flex-col items-start gap-1 p-4 text-start",
    className
  )
  return to ? (
    <Link
      to={to}
      className={cn(
        base,
        "focus-ring transition-colors outline-none hover:bg-gray-alpha-50"
      )}
    >
      {body}
    </Link>
  ) : (
    <div className={base}>{body}</div>
  )
}

/** A row of stats inside a DashboardTile, divided like stat tabs (bleeds to the tile edge). */
export function DashboardStatRow({
  className,
  children,
}: {
  className?: string
  children: ReactNode
}) {
  return (
    <div
      className={cn(
        "-m-5 grid grid-cols-2 gap-px overflow-hidden rounded-2xl bg-gray-alpha-150 @3xl/main:grid-cols-3 @6xl/main:grid-cols-6 [&>*]:bg-background",
        className
      )}
    >
      {children}
    </div>
  )
}

/**
 * Full-width collapsible footer row at the bottom of a DashboardTile (e.g. billing
 * Windows" row): 32px icon tile, semibold title with an optional badge, muted description, and
 * "Show"/"Hide" with a chevron that turns when open. `children` is the revealed content.
 */
export function DashboardTileFooter({
  icon: Icon,
  title,
  description,
  badge,
  showLabel,
  hideLabel,
  children,
}: {
  icon: LucideIcon
  title: string
  description?: string
  badge?: ReactNode
  showLabel: string
  hideLabel: string
  children: ReactNode
}) {
  return (
    <div className="-mx-5 mt-6 -mb-5 overflow-hidden rounded-b-2xl border-t bg-background">
      <Collapsible>
        <CollapsibleTrigger className="group flex w-full items-center gap-3 px-5 py-3.5 text-left focus-ring hover:bg-gray-alpha-50 data-[state=open]:bg-gray-alpha-50">
          <span className="flex size-8 shrink-0 items-center justify-center rounded-lg bg-gray-75">
            <Icon
              aria-hidden
              strokeWidth={1.5}
              className="size-[18px] text-foreground"
            />
          </span>
          <span className="min-w-0 flex-1">
            <span className="flex flex-wrap items-center gap-x-2 gap-y-1">
              <span className="text-sm font-semibold text-foreground">
                {title}
              </span>
              {badge}
            </span>
            {description ? (
              <span className="mt-0.5 block text-xs font-normal text-secondary">
                {description}
              </span>
            ) : null}
          </span>
          <span className="flex shrink-0 items-center gap-1.5 text-secondary">
            <span className="text-sm font-medium text-foreground">
              <span className="group-data-[state=open]:hidden">
                {showLabel}
              </span>
              <span className="hidden group-data-[state=open]:inline">
                {hideLabel}
              </span>
            </span>
            <ChevronRightIcon
              aria-hidden
              strokeWidth={1.5}
              className="size-[18px] transition-transform group-data-[state=open]:rotate-90"
            />
          </span>
        </CollapsibleTrigger>
        <CollapsibleContent className="border-t px-5 py-4">
          {children}
        </CollapsibleContent>
      </Collapsible>
    </div>
  )
}

/** Count chip next to a footer title (`rounded-md bg-gray-75 text-xs`). */
export function CountChip({ children }: { children: ReactNode }) {
  return (
    <span className="rounded-md bg-gray-75 px-1.5 py-0.5 text-xs text-secondary tabular-nums">
      {children}
    </span>
  )
}

/**
 * Small two-to-four option toggle inside a tile header (e.g. "Linear | Log"):
 * `h-8 rounded-[10px] border bg-gray-alpha-50 p-0.5`, items `h-7 rounded-lg text-xs`.
 */
export function TileToggle<T extends string>({
  value,
  options,
  onChange,
  label,
}: {
  value: T
  options: { value: T; label: string }[]
  onChange: (value: T) => void
  label: string
}) {
  return (
    <div
      role="group"
      aria-label={label}
      className="inline-flex h-8 items-center rounded-[10px] border border-gray-alpha-200 bg-gray-alpha-50 p-0.5"
    >
      {options.map((option) => (
        <button
          key={option.value}
          type="button"
          aria-pressed={option.value === value}
          onClick={() => onChange(option.value)}
          className={cn(
            "inline-flex h-7 items-center gap-1 rounded-lg px-2.5 text-xs font-medium focus-ring",
            option.value === value
              ? "bg-background text-foreground shadow-sm"
              : "text-secondary hover:text-foreground"
          )}
        >
          {option.label}
        </button>
      ))}
    </div>
  )
}
