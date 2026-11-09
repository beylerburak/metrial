import * as React from "react"
import { cva } from "class-variance-authority"
import { Switch as SwitchPrimitive } from "radix-ui"

import { cn } from "@/lib/utils"

/* Switch: foreground track when on, gray-alpha-200 when off; the thumb stretches while pressed. */
const switchVariants = cva(
  "peer group/switch relative inline-flex shrink-0 cursor-pointer rounded-full border-2 border-transparent focus-ring transition-colors duration-150 ease-in-out outline-none disabled:cursor-not-allowed disabled:opacity-50 aria-invalid:ring-1 aria-invalid:ring-red-500 data-[state=checked]:bg-foreground data-[state=unchecked]:bg-gray-alpha-200",
  {
    variants: {
      size: {
        "2xs": "h-3.5 w-6",
        xs: "h-4 w-7",
        sm: "h-4.5 w-8",
        md: "h-5 w-9",
        lg: "h-6 w-11",
      },
    },
    defaultVariants: { size: "md" },
  }
)

const thumbVariants = cva(
  "pointer-events-none absolute left-0 flex rounded-full bg-background shadow-lg ring-0 transition-all duration-150 ease-in-out",
  {
    variants: {
      size: {
        "2xs":
          "h-2.5 w-2.5 group-active/switch:w-3 data-[state=checked]:left-2.5 data-[state=checked]:group-active/switch:left-1.5",
        xs: "h-3 w-3 group-active/switch:w-3.5 data-[state=checked]:left-3 data-[state=checked]:group-active/switch:left-2",
        sm: "h-3.5 w-3.5 group-active/switch:w-4 data-[state=checked]:left-3.5 data-[state=checked]:group-active/switch:left-2.5",
        md: "h-4 w-4 group-active/switch:w-5 data-[state=checked]:left-4 data-[state=checked]:group-active/switch:left-3",
        lg: "h-5 w-5 group-active/switch:w-6 data-[state=checked]:left-5 data-[state=checked]:group-active/switch:left-4",
      },
    },
    defaultVariants: { size: "md" },
  }
)

type SwitchSize = "2xs" | "xs" | "sm" | "md" | "lg"

function Switch({
  className,
  size = "md",
  ...props
}: React.ComponentProps<typeof SwitchPrimitive.Root> & {
  /** `default` is kept as an alias of `md`. */
  size?: SwitchSize | "default"
}) {
  const s: SwitchSize = size === "default" ? "md" : size
  return (
    <SwitchPrimitive.Root
      data-slot="switch"
      data-size={s}
      className={cn(switchVariants({ size: s }), className)}
      {...props}
    >
      <SwitchPrimitive.Thumb
        data-slot="switch-thumb"
        className={thumbVariants({ size: s })}
      />
    </SwitchPrimitive.Root>
  )
}

export { Switch }
