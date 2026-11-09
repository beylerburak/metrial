import * as React from "react"
import { cn } from "@/lib/utils"
import { Tooltip as TooltipPrimitive } from "radix-ui"

function TooltipProvider({
  delayDuration = 0,
  ...props
}: React.ComponentProps<typeof TooltipPrimitive.Provider>) {
  return (
    <TooltipPrimitive.Provider
      data-slot="tooltip-provider"
      delayDuration={delayDuration}
      {...props}
    />
  )
}

function Tooltip({
  ...props
}: React.ComponentProps<typeof TooltipPrimitive.Root>) {
  return <TooltipPrimitive.Root data-slot="tooltip" {...props} />
}

function TooltipTrigger({
  ...props
}: React.ComponentProps<typeof TooltipPrimitive.Trigger>) {
  return <TooltipPrimitive.Trigger data-slot="tooltip-trigger" {...props} />
}

/**
 * Tooltip: a small foreground-coloured chip (`bg-foreground text-background text-xs
 * font-medium`, 8px radius, padding in em), 8px from the trigger, with an 11×5 arrow.
 */
function TooltipContent({
  className,
  sideOffset = 8,
  collisionPadding = 8,
  children,
  ...props
}: React.ComponentProps<typeof TooltipPrimitive.Content>) {
  return (
    <TooltipPrimitive.Portal>
      <TooltipPrimitive.Content
        data-slot="tooltip-content"
        sideOffset={sideOffset}
        collisionPadding={collisionPadding}
        className={cn(
          "pointer-events-none z-50 inline-flex w-fit max-w-xs origin-(--radix-tooltip-content-transform-origin) items-center gap-1.5 rounded-lg bg-foreground px-[0.625em] py-[0.375em] text-xs font-medium text-background has-data-[slot=kbd]:pr-[0.375em] **:data-[slot=kbd]:relative **:data-[slot=kbd]:isolate **:data-[slot=kbd]:z-50",
          "animate-in ease-out zoom-in-75 [animation-duration:200ms] fade-in data-[state=closed]:animate-out data-[state=closed]:ease-in data-[state=closed]:zoom-out-75 data-[state=closed]:[animation-duration:150ms] data-[state=closed]:fade-out",
          className
        )}
        {...props}
      >
        {children}
        <TooltipPrimitive.Arrow asChild width={11} height={5}>
          <svg
            width="11"
            height="5"
            viewBox="0 0 11 5"
            className="fill-foreground"
            aria-hidden
          >
            <path d="M0 0H11L6.50901 4.08272C5.93688 4.60284 5.06312 4.60284 4.49099 4.08272L0 0Z" />
          </svg>
        </TooltipPrimitive.Arrow>
      </TooltipPrimitive.Content>
    </TooltipPrimitive.Portal>
  )
}

export { Tooltip, TooltipContent, TooltipProvider, TooltipTrigger }
