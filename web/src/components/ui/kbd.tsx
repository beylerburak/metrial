import * as React from "react"
import { cva, type VariantProps } from "class-variance-authority"

import { cn } from "@/lib/utils"

/* Kbd. `tone="dark"` is for use on a foreground surface (tooltips). */
const kbdVariants = cva("center w-fit shrink-0 font-sans font-medium", {
  variants: {
    appearance: {
      bordered: "h-5 min-w-5 rounded-md border px-1 text-xs",
      plain: "text-xs",
    },
    tone: { light: "", dark: "" },
  },
  compoundVariants: [
    {
      appearance: "bordered",
      tone: "light",
      class: "border-foreground/15 text-foreground/50",
    },
    {
      appearance: "bordered",
      tone: "dark",
      class: "border-background/20 text-background/80",
    },
    { appearance: "plain", tone: "light", class: "text-foreground/50" },
    { appearance: "plain", tone: "dark", class: "text-background/80" },
  ],
  defaultVariants: { appearance: "bordered", tone: "light" },
})

function Kbd({
  className,
  appearance,
  tone,
  ...props
}: React.ComponentProps<"kbd"> & VariantProps<typeof kbdVariants>) {
  return (
    <kbd
      data-slot="kbd"
      className={cn(kbdVariants({ appearance, tone }), className)}
      {...props}
    />
  )
}

export { Kbd }
