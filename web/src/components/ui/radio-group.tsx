import * as React from "react"
import { RadioGroup as RadioGroupPrimitive } from "radix-ui"

import { cn } from "@/lib/utils"

function RadioGroup({
  className,
  ...props
}: React.ComponentProps<typeof RadioGroupPrimitive.Root>) {
  return (
    <RadioGroupPrimitive.Root
      data-slot="radio-group"
      className={cn("grid w-full gap-3", className)}
      {...props}
    />
  )
}

/*
 * Radio: a 16px round
 * `border-border bg-background` dot; checked turns the border into a 3.5px `border-primary`
 * ring, so the white centre reads as the dot. No separate indicator element.
 */
function RadioGroupItem({
  className,
  ...props
}: React.ComponentProps<typeof RadioGroupPrimitive.Item>) {
  return (
    <RadioGroupPrimitive.Item
      data-slot="radio-group-item"
      className={cn(
        "peer relative aspect-square size-4 shrink-0 rounded-full border border-border bg-background focus-ring transition-[border] duration-100 outline-none after:absolute after:-inset-2 disabled:cursor-not-allowed disabled:opacity-50 aria-invalid:border-red-500 data-[state=checked]:border-[3.5px] data-[state=checked]:border-primary",
        className
      )}
      {...props}
    />
  )
}

export { RadioGroup, RadioGroupItem }
