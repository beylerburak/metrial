import * as React from "react"
import { cva, type VariantProps } from "class-variance-authority"
import { cn } from "@/lib/utils"
import { Tabs as TabsPrimitive } from "radix-ui"

/*
 * Tabs (docs/ui.md, "Tabs"). Variants:
 * - underlined (alias `line`): page tabs. A bar with a 1px bottom line (an inset shadow, so it
 *   survives horizontal scrolling); the active trigger
 *   gets a 1.5px `gray-alpha-800` underline and, on desktop, an outlined 10px pill around its
 *   icon + label. Inactive triggers turn foreground on hover (with a faint pill on desktop).
 * - pill: outlined track, active segment filled with foreground.
 * - muted-pill (alias `default`): `gray-75` track, active segment background + border (segmented).
 * - secondary-pill: no track, active segment `gray-alpha-100`.
 */

function Tabs({
  className,
  orientation = "horizontal",
  ...props
}: React.ComponentProps<typeof TabsPrimitive.Root>) {
  return (
    <TabsPrimitive.Root
      data-slot="tabs"
      data-orientation={orientation}
      className={cn(
        "group/tabs flex gap-2 data-[orientation=horizontal]:flex-col",
        className
      )}
      {...props}
    />
  )
}

type TabsVariant =
  "underlined" | "line" | "pill" | "muted-pill" | "secondary-pill" | "default"

const pill =
  "no-scrollbar items-center justify-start overflow-x-auto overflow-y-hidden overscroll-x-contain rounded-[10px] h-9 p-1 w-fit max-w-full"

const tabsListVariants = cva("group/tabs-list inline-flex text-secondary", {
  variants: {
    variant: {
      underlined:
        "no-scrollbar h-11 w-full gap-1.5 overflow-x-auto overflow-y-hidden overscroll-x-contain pt-0.5 shadow-[inset_0_-1px_0_var(--border)]",
      line: "no-scrollbar h-11 w-full gap-1.5 overflow-x-auto overflow-y-hidden overscroll-x-contain pt-0.5 shadow-[inset_0_-1px_0_var(--border)]",
      pill: cn(pill, "border border-border"),
      "muted-pill": cn(pill, "bg-gray-75"),
      default: cn(pill, "bg-gray-75"),
      "secondary-pill": pill,
    },
  },
  defaultVariants: { variant: "muted-pill" },
})

function normalize(variant: TabsVariant | null | undefined) {
  if (variant === "line") return "underlined"
  if (variant === "default" || !variant) return "muted-pill"
  return variant
}

function TabsList({
  className,
  variant = "muted-pill",
  ...props
}: React.ComponentProps<typeof TabsPrimitive.List> &
  VariantProps<typeof tabsListVariants>) {
  const list = React.useRef<HTMLDivElement>(null)
  const shown = React.useRef<string>(undefined)
  // A bar wider than the screen scrolls: bring a newly active tab into view (sideways only).
  React.useLayoutEffect(() => {
    const bar = list.current
    const active = bar?.querySelector<HTMLElement>("[data-state=active]")
    if (!bar || !active || shown.current === active.id) return
    shown.current = active.id
    if (bar.scrollWidth <= bar.clientWidth) return
    const box = bar.getBoundingClientRect()
    const tab = active.getBoundingClientRect()
    if (tab.left < box.left || tab.right > box.right)
      bar.scrollLeft += tab.left - box.left - (box.width - tab.width) / 2
  })
  return (
    <TabsPrimitive.List
      ref={list}
      data-slot="tabs-list"
      data-variant={normalize(variant)}
      className={cn(tabsListVariants({ variant }), className)}
      {...props}
    />
  )
}

function TabsTrigger({
  className,
  children,
  ...props
}: React.ComponentProps<typeof TabsPrimitive.Trigger>) {
  return (
    <TabsPrimitive.Trigger
      data-slot="tabs-trigger"
      className={cn(
        "group/tab relative whitespace-nowrap focus-ring ring-offset-background transition-colors disabled:pointer-events-none disabled:opacity-50",
        "[&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-[18px]",
        // underlined (page tabs)
        "group-data-[variant=underlined]/tabs-list:inline-flex group-data-[variant=underlined]/tabs-list:shrink-0 group-data-[variant=underlined]/tabs-list:items-center group-data-[variant=underlined]/tabs-list:justify-center group-data-[variant=underlined]/tabs-list:border-b-[1.5px] group-data-[variant=underlined]/tabs-list:border-transparent group-data-[variant=underlined]/tabs-list:px-0 group-data-[variant=underlined]/tabs-list:py-1 group-data-[variant=underlined]/tabs-list:text-sm group-data-[variant=underlined]/tabs-list:font-medium group-data-[variant=underlined]/tabs-list:hover:text-foreground group-data-[variant=underlined]/tabs-list:data-[state=active]:border-gray-alpha-800 group-data-[variant=underlined]/tabs-list:data-[state=active]:text-foreground group-data-[variant=underlined]/tabs-list:lg:pb-2.5",
        // pill variants
        "group-data-[variant=pill]/tabs-list:inline-flex group-data-[variant=pill]/tabs-list:h-full group-data-[variant=pill]/tabs-list:items-center group-data-[variant=pill]/tabs-list:justify-center group-data-[variant=pill]/tabs-list:rounded-[7px] group-data-[variant=pill]/tabs-list:px-3 group-data-[variant=pill]/tabs-list:text-sm group-data-[variant=pill]/tabs-list:font-medium group-data-[variant=pill]/tabs-list:text-secondary group-data-[variant=pill]/tabs-list:transition-colors group-data-[variant=pill]/tabs-list:hover:text-foreground group-data-[variant=pill]/tabs-list:data-[state=active]:bg-foreground group-data-[variant=pill]/tabs-list:data-[state=active]:text-background group-data-[variant=pill]/tabs-list:data-[state=inactive]:hover:bg-gray-alpha-50",
        "group-data-[variant=muted-pill]/tabs-list:inline-flex group-data-[variant=muted-pill]/tabs-list:h-full group-data-[variant=muted-pill]/tabs-list:flex-1 group-data-[variant=muted-pill]/tabs-list:items-center group-data-[variant=muted-pill]/tabs-list:justify-center group-data-[variant=muted-pill]/tabs-list:rounded-[7px] group-data-[variant=muted-pill]/tabs-list:border group-data-[variant=muted-pill]/tabs-list:border-transparent group-data-[variant=muted-pill]/tabs-list:px-3 group-data-[variant=muted-pill]/tabs-list:text-sm group-data-[variant=muted-pill]/tabs-list:font-medium group-data-[variant=muted-pill]/tabs-list:text-secondary group-data-[variant=muted-pill]/tabs-list:hover:text-foreground group-data-[variant=muted-pill]/tabs-list:data-[state=active]:border-border group-data-[variant=muted-pill]/tabs-list:data-[state=active]:bg-background group-data-[variant=muted-pill]/tabs-list:data-[state=active]:text-foreground group-data-[variant=muted-pill]/tabs-list:data-[state=inactive]:hover:bg-gray-alpha-50",
        "group-data-[variant=secondary-pill]/tabs-list:inline-flex group-data-[variant=secondary-pill]/tabs-list:h-full group-data-[variant=secondary-pill]/tabs-list:items-center group-data-[variant=secondary-pill]/tabs-list:justify-center group-data-[variant=secondary-pill]/tabs-list:rounded-[7px] group-data-[variant=secondary-pill]/tabs-list:px-3 group-data-[variant=secondary-pill]/tabs-list:text-sm group-data-[variant=secondary-pill]/tabs-list:font-medium group-data-[variant=secondary-pill]/tabs-list:text-secondary group-data-[variant=secondary-pill]/tabs-list:hover:text-foreground group-data-[variant=secondary-pill]/tabs-list:data-[state=active]:bg-gray-alpha-100 group-data-[variant=secondary-pill]/tabs-list:data-[state=active]:text-foreground group-data-[variant=secondary-pill]/tabs-list:data-[state=inactive]:hover:bg-gray-alpha-50",
        className
      )}
      {...props}
    >
      <span
        data-slot="tabs-trigger-inner"
        className={cn(
          "inline-flex items-center gap-1.5",
          // underlined: icon 18px + mr-2, outlined pill around the active tab on desktop
          "group-data-[variant=underlined]/tabs-list:gap-2 group-data-[variant=underlined]/tabs-list:rounded-[10px] group-data-[variant=underlined]/tabs-list:border group-data-[variant=underlined]/tabs-list:border-transparent group-data-[variant=underlined]/tabs-list:transition-colors group-data-[variant=underlined]/tabs-list:lg:px-2.5 group-data-[variant=underlined]/tabs-list:lg:py-1 group-data-[variant=underlined]/tabs-list:lg:group-data-[state=active]/tab:border-gray-alpha-200 group-data-[variant=underlined]/tabs-list:lg:group-data-[state=inactive]/tab:group-hover/tab:bg-gray-alpha-50"
        )}
      >
        {children}
      </span>
    </TabsPrimitive.Trigger>
  )
}

function TabsContent({
  className,
  ...props
}: React.ComponentProps<typeof TabsPrimitive.Content>) {
  return (
    <TabsPrimitive.Content
      data-slot="tabs-content"
      className={cn("flex-1 text-sm outline-none", className)}
      {...props}
    />
  )
}

export { Tabs, TabsList, TabsTrigger, TabsContent, tabsListVariants }
