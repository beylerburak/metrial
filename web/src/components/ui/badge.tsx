import * as React from "react"
import { cva, type VariantProps } from "class-variance-authority"
import { Slot } from "radix-ui"

import { cn } from "@/lib/utils"

/*
 * Badge (docs/ui.md, "Badge"). The hue variants use the theme-flipping palettes
 * (`bg-green-100 text-green-950` stays readable in dark). `ghost` and `link` are kept for
 * existing callers.
 */
const badgeVariants = cva(
  "group/badge inline-flex w-fit shrink-0 items-center gap-1 rounded-full border border-transparent font-medium whitespace-nowrap focus-ring transition-colors [&>svg]:pointer-events-none [&>svg]:size-3",
  {
    variants: {
      variant: {
        default: "bg-gray-100 text-gray-900",
        primary: "bg-foreground text-background",
        secondary: "bg-gray-alpha-100 text-foreground",
        destructive:
          "bg-red-100 text-red-950 dark:bg-red-500/20 dark:text-red-900",
        success:
          "bg-green-100 text-green-950 dark:bg-green-500/15 dark:text-green-900",
        warning: "bg-amber-100 text-amber-900 dark:bg-amber-500/15",
        info: "bg-blue-100 text-blue-600",
        purple: "bg-purple-100 text-purple-900",
        outline: "border-gray-alpha-200 text-foreground",
        ghost: "text-secondary hover:bg-gray-alpha-100",
        link: "text-foreground underline-offset-4 hover:underline",
      },
      size: {
        lg: "h-6.5 px-2.5 text-xm",
        md: "h-6 px-2.5 text-xs",
        sm: "h-5 px-2 text-xs",
        xs: "h-4 px-1.5 text-2xs",
      },
      interactive: {
        true: "cursor-pointer select-none disabled:cursor-not-allowed",
        false: "",
      },
    },
    compoundVariants: [
      {
        interactive: true,
        variant: "primary",
        class:
          "hover:bg-gray-800 active:bg-gray-700 disabled:bg-gray-400 disabled:text-gray-100 data-[state=on]:bg-gray-700 data-[state=open]:bg-gray-700",
      },
      {
        interactive: true,
        variant: "secondary",
        class:
          "hover:bg-gray-alpha-150 active:bg-gray-alpha-200 disabled:bg-gray-alpha-100 disabled:text-subtle data-[state=on]:bg-gray-alpha-200 data-[state=open]:bg-gray-alpha-200",
      },
      {
        interactive: true,
        variant: "warning",
        class:
          "hover:bg-amber-200 active:bg-amber-200 data-[state=on]:bg-amber-200 data-[state=open]:bg-amber-200 dark:hover:bg-amber-500/25",
      },
      {
        interactive: true,
        variant: "destructive",
        class:
          "hover:bg-red-200 active:bg-red-200 data-[state=on]:bg-red-200 data-[state=open]:bg-red-200 dark:hover:bg-red-500/30",
      },
      {
        interactive: true,
        variant: "outline",
        class:
          "hover:border-gray-alpha-300 hover:bg-gray-alpha-50 active:border-gray-alpha-300 active:bg-gray-alpha-100 disabled:border-gray-alpha-200 disabled:bg-background disabled:text-subtle data-[state=on]:border-gray-alpha-300 data-[state=on]:bg-gray-alpha-50 data-[state=open]:border-gray-alpha-300 data-[state=open]:bg-gray-alpha-50",
      },
    ],
    defaultVariants: {
      variant: "primary",
      size: "md",
      interactive: false,
    },
  }
)

function Badge({
  className,
  variant = "primary",
  size = "md",
  interactive = false,
  asChild = false,
  ...props
}: React.ComponentProps<"span"> &
  VariantProps<typeof badgeVariants> & { asChild?: boolean }) {
  const Comp = asChild ? Slot.Root : "span"

  return (
    <Comp
      data-slot="badge"
      data-variant={variant}
      className={cn(badgeVariants({ variant, size, interactive }), className)}
      {...props}
    />
  )
}

export { Badge, badgeVariants }
