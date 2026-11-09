import * as React from "react"
import { cva, type VariantProps } from "class-variance-authority"
import { Loader2Icon } from "lucide-react"
import { Slot } from "radix-ui"

import { cn } from "@/lib/utils"

/*
 * Button (docs/ui.md, "Button"). The only additions
 * are the `default` (= primary) and `secondary` variants, the `default` (= md) size and the
 * square `icon-*` sizes, kept for our existing callers.
 * md's trailing icon sits 5px from the label (theirs: `ml-[5px]`), 1px closer than the leading one.
 *
 * Icons: a direct child <svg> gets icon size for the button size, and the button
 * pulls its padding in by the leading-icon margin (e.g. sm: 18px icon, -3px / 5px). Mark a
 * trailing icon with `data-icon="inline-end"`.
 */
const buttonVariants = cva(
  "group/button relative inline-flex shrink-0 items-center justify-center text-sm font-medium whitespace-nowrap focus-ring transition-colors duration-75 outline-none select-none disabled:pointer-events-none data-[loading=true]:pointer-events-none data-[loading=true]:text-transparent! [&_svg]:pointer-events-none [&_svg]:shrink-0",
  {
    variants: {
      variant: {
        primary:
          "bg-foreground text-background shadow-none hover:bg-gray-800 active:bg-gray-700 disabled:bg-gray-400 disabled:text-gray-100 data-[state=on]:bg-gray-700 data-[state=open]:bg-gray-700",
        default:
          "bg-foreground text-background shadow-none hover:bg-gray-800 active:bg-gray-700 disabled:bg-gray-400 disabled:text-gray-100 data-[state=on]:bg-gray-700 data-[state=open]:bg-gray-700",
        outline:
          "border border-gray-alpha-200 bg-background bg-clip-padding text-foreground shadow-none hover:border-gray-alpha-300 hover:bg-gray-alpha-50 active:border-gray-alpha-300 active:bg-gray-alpha-100 disabled:border-gray-alpha-200 disabled:bg-background disabled:text-subtle data-[state=on]:border-gray-alpha-300 data-[state=on]:bg-gray-alpha-50 data-[state=open]:border-gray-alpha-300 data-[state=open]:bg-gray-alpha-50",
        secondary:
          "bg-gray-alpha-100 text-foreground hover:bg-gray-alpha-150 active:bg-gray-alpha-200 disabled:bg-gray-alpha-100 disabled:text-subtle data-[state=on]:bg-gray-alpha-200 data-[state=open]:bg-gray-alpha-200",
        ghost:
          "bg-transparent text-foreground hover:bg-gray-alpha-100 active:bg-gray-alpha-200 disabled:bg-transparent disabled:text-subtle data-[state=on]:bg-gray-alpha-200 data-[state=on]:text-foreground data-[state=open]:bg-gray-alpha-200 data-[state=open]:text-foreground",
        destructive:
          "border border-red-500 bg-background/20 text-error hover:bg-red-500/10 active:bg-red-500/20 disabled:border-red-300 disabled:bg-background/20 disabled:text-red-400",
        link: "h-auto! bg-transparent p-0! text-foreground shadow-none disabled:text-subtle",
        overlay:
          "cursor-pointer bg-black/60 text-white ring-1 ring-white/10 backdrop-blur-xs transition-[opacity,background-color] duration-200 hover:bg-black/80",
      },
      size: {
        "3xs":
          "h-5 gap-[3px] rounded-md px-1.5 text-2xs has-[>svg:not([data-icon=inline-end])]:pl-1 has-[>svg[data-icon=inline-end]]:pr-1 [&_svg:not([class*='size-'])]:size-3",
        "2xs":
          "h-6 gap-[3px] rounded-md px-1.5 text-xs has-[>svg:not([data-icon=inline-end])]:pl-1 has-[>svg[data-icon=inline-end]]:pr-1 [&_svg:not([class*='size-'])]:size-3.5",
        xs: "h-7 gap-1 rounded-lg px-2 text-xm has-[>svg:not([data-icon=inline-end])]:pl-1.5 has-[>svg[data-icon=inline-end]]:pr-1.5 [&_svg:not([class*='size-'])]:size-3.5",
        sm: "h-8 gap-[5px] rounded-[0.6rem] px-2.5 text-xm has-[>svg:not([data-icon=inline-end])]:pl-[7px] has-[>svg[data-icon=inline-end]]:pr-[7px] [&_svg:not([class*='size-'])]:size-[18px]",
        md: "h-9 gap-1.5 rounded-[10px] px-3 has-[>svg:not([data-icon=inline-end])]:pl-[9px] has-[>svg[data-icon=inline-end]]:pr-[9px] [&>svg[data-icon=inline-end]]:-ml-px [&_svg:not([class*='size-'])]:size-[18px]",
        default:
          "h-9 gap-1.5 rounded-[10px] px-3 has-[>svg:not([data-icon=inline-end])]:pl-[9px] has-[>svg[data-icon=inline-end]]:pr-[9px] [&>svg[data-icon=inline-end]]:-ml-px [&_svg:not([class*='size-'])]:size-[18px]",
        lg: "h-10 gap-1.5 rounded-xl px-4 has-[>svg:not([data-icon=inline-end])]:pl-[9px] has-[>svg[data-icon=inline-end]]:pr-[9px] [&_svg:not([class*='size-'])]:size-5",
        "icon-3xs":
          "size-5 rounded-md p-0 [&_svg:not([class*='size-'])]:size-3",
        "icon-2xs":
          "size-6 rounded-md p-0 [&_svg:not([class*='size-'])]:size-3.5",
        "icon-xs": "size-7 rounded-lg p-0 [&_svg:not([class*='size-'])]:size-4",
        "icon-sm":
          "size-8 rounded-[10px] p-0 [&_svg:not([class*='size-'])]:size-[18px]",
        icon: "size-9 rounded-[10px] p-0 [&_svg:not([class*='size-'])]:size-[18px]",
        "icon-lg":
          "size-10 rounded-xl p-0 [&_svg:not([class*='size-'])]:size-5",
      },
    },
    compoundVariants: [
      // Icon-only buttons have no padding to pull in.
      {
        size: ["icon-3xs", "icon-2xs", "icon-xs", "icon-sm", "icon", "icon-lg"],
        className: "px-0!",
      },
    ],
    defaultVariants: {
      variant: "default",
      size: "default",
    },
  }
)

type ButtonProps = React.ComponentProps<"button"> &
  VariantProps<typeof buttonVariants> & {
    asChild?: boolean
    /** Keeps the button's size, hides its label and shows a spinner; also disables it. */
    loading?: boolean
  }

function Button({
  className,
  variant = "default",
  size = "default",
  asChild = false,
  loading = false,
  disabled,
  children,
  ...props
}: ButtonProps) {
  const Comp = asChild ? Slot.Root : "button"

  return (
    <Comp
      data-slot="button"
      data-variant={variant}
      data-size={size}
      data-loading={loading || undefined}
      aria-busy={loading || undefined}
      disabled={asChild ? undefined : disabled}
      aria-disabled={loading || undefined}
      className={cn(buttonVariants({ variant, size, className }))}
      {...props}
    >
      {asChild ? (
        children
      ) : (
        <>
          {children}
          {loading ? (
            <span className="overlay center text-current">
              <Loader2Icon
                aria-hidden
                className={cn(
                  "size-4! animate-spin",
                  variant === "default" || variant === "primary"
                    ? "text-background"
                    : "text-foreground"
                )}
              />
            </span>
          ) : null}
        </>
      )}
    </Comp>
  )
}

export { Button, buttonVariants, type ButtonProps }
