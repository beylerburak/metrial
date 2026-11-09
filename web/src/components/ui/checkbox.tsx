import * as React from "react"
import { cva } from "class-variance-authority"
import { CheckIcon, MinusIcon } from "lucide-react"
import { Checkbox as CheckboxPrimitive } from "radix-ui"

import { cn } from "@/lib/utils"

/* Checkbox: 6px radius, border token, gray-alpha-900 fill when checked. */
const checkboxVariants = cva(
  "group/checkbox peer relative shrink-0 rounded-md border border-border shadow focus-ring outline-none after:absolute after:-inset-2 disabled:cursor-not-allowed disabled:opacity-50 aria-invalid:border-red-500 data-[state=checked]:bg-gray-alpha-900 data-[state=checked]:text-background data-[state=indeterminate]:bg-gray-alpha-900 data-[state=indeterminate]:text-background",
  {
    variants: { size: { md: "h-5 w-5", sm: "h-4 w-4" } },
    defaultVariants: { size: "md" },
  }
)

function Checkbox({
  className,
  size = "md",
  ...props
}: React.ComponentProps<typeof CheckboxPrimitive.Root> & {
  size?: "md" | "sm"
}) {
  return (
    <CheckboxPrimitive.Root
      data-slot="checkbox"
      className={cn(checkboxVariants({ size }), className)}
      {...props}
    >
      <CheckboxPrimitive.Indicator
        data-slot="checkbox-indicator"
        className={cn(
          "center h-full w-full text-current",
          size === "sm" ? "[&>svg]:size-3" : "[&>svg]:size-3.5"
        )}
      >
        {props.checked === "indeterminate" ? (
          <MinusIcon strokeWidth={2.5} />
        ) : (
          <CheckIcon strokeWidth={2.5} />
        )}
      </CheckboxPrimitive.Indicator>
    </CheckboxPrimitive.Root>
  )
}

export { Checkbox }
