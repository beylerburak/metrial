import { cva, type VariantProps } from "class-variance-authority"
import type { LucideIcon } from "lucide-react"
import type { ReactNode } from "react"

import { cn } from "@/lib/utils"

const calloutVariants = cva("flex items-center rounded-xl font-medium", {
  variants: {
    size: {
      xs: "gap-0.5 p-2 text-xs",
      sm: "gap-1.5 p-4 text-sm",
    },
    variant: {
      info: "bg-gray-75 text-foreground",
      caution: "bg-amber-100 text-amber-900 dark:bg-amber-500/15",
      warning: "bg-red-100 text-red-700 dark:bg-red-500/15",
    },
  },
  defaultVariants: { size: "sm", variant: "info" },
})

type CalloutProps = VariantProps<typeof calloutVariants> & {
  icon: LucideIcon
  /** Short sentence in semibold. */
  lead: string
  /** Muted explanation after the lead. */
  children?: ReactNode
  /** One optional button, `<Button variant="outline" size="sm">`. */
  action?: ReactNode
  className?: string
}

/**
 * Hint or call to action (docs/ui.md): `bg-gray-75 rounded-xl p-4`,
 * 20px icon, a semibold lead followed by muted text, one optional outline `sm` button on the
 * right. `caution` (amber) and `warning` (red) for problems.
 */
export function Callout({
  icon: Icon,
  lead,
  children,
  action,
  size,
  variant,
  className,
}: CalloutProps) {
  return (
    <div
      role="note"
      className={cn(calloutVariants({ size, variant }), className)}
    >
      <Icon aria-hidden strokeWidth={1.5} className="size-5 shrink-0" />
      <div
        className={cn(
          "mr-auto min-w-0 wrap-anywhere",
          size === "xs" ? "mt-0.5 px-1" : "px-1.5"
        )}
      >
        <strong className="font-semibold">{lead}</strong>
        {children ? (
          <>
            {" "}
            <span
              className={cn(
                "font-normal",
                variant === "caution" || variant === "warning"
                  ? "opacity-80"
                  : "text-secondary"
              )}
            >
              {children}
            </span>
          </>
        ) : null}
      </div>
      {action ? <div className="shrink-0">{action}</div> : null}
    </div>
  )
}
