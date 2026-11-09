import * as React from "react"
import { cva } from "class-variance-authority"

import { cn } from "@/lib/utils"

/*
 * Input: transparent field, gray-alpha-200 border (300 on hover), foreground
 * border plus a 0.5px foreground ring on focus. Sizes as the Button sizes; default md (h-9).
 */
const inputVariants = cva(
  "flex w-full min-w-0 border border-gray-alpha-200 bg-transparent bg-clip-padding text-foreground shadow-none transition-colors outline-none file:border-0 file:bg-transparent file:font-medium placeholder:text-subtle hover:border-gray-alpha-300 focus-visible:border-foreground focus-visible:ring-[0.5px] focus-visible:ring-foreground focus-visible:hover:border-foreground disabled:cursor-not-allowed disabled:opacity-50 aria-invalid:border-red-500 aria-invalid:focus-visible:ring-red-500 [&:-webkit-autofill]:shadow-[inset_0_0_0px_1000px_var(--background)] [&:-webkit-autofill]:[-webkit-text-fill-color:var(--foreground)]",
  {
    variants: {
      size: {
        "2xs": "h-6 rounded-md px-1.5 py-1 text-xs file:text-xs",
        xs: "h-7 rounded-lg px-2 py-1 text-xs file:text-xs",
        sm: "h-8 rounded-lg px-2.5 py-1.5 text-xm file:text-xm",
        md: "h-9 rounded-[10px] px-3 py-1 text-sm file:text-sm",
        lg: "h-10 rounded-xl px-4 py-2.5 text-sm file:text-sm",
      },
    },
    defaultVariants: { size: "md" },
  }
)

type InputSize = "2xs" | "xs" | "sm" | "md" | "lg"

function Input({
  className,
  type,
  size = "md",
  ...props
}: Omit<React.ComponentProps<"input">, "size"> & {
  size?: InputSize | "default"
}) {
  const s: InputSize = size === "default" ? "md" : size
  return (
    <input
      type={type}
      data-slot="input"
      data-size={s}
      className={cn(inputVariants({ size: s }), className)}
      {...props}
    />
  )
}

export { Input, inputVariants }
