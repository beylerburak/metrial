import type { ComponentProps } from "react"

import { cn } from "@/lib/utils"

/**
 * Header button: outline, h-8 px-2.5, 13px text, 0.6rem radius `icon` makes it a 32px square.
 */
export const headerButtonClass =
  "relative inline-flex items-center justify-center whitespace-nowrap font-medium transition-colors duration-75 focus-ring bg-background bg-clip-padding border border-gray-alpha-200 hover:bg-gray-alpha-50 active:bg-gray-alpha-100 hover:border-gray-alpha-300 text-foreground shadow-none active:border-gray-alpha-300 data-[state=open]:bg-gray-alpha-50 data-[state=open]:border-gray-alpha-300 h-8 text-xm rounded-[0.6rem] shrink-0"

export function HeaderButton({
  icon = false,
  className,
  ...props
}: ComponentProps<"button"> & { icon?: boolean }) {
  return (
    <button
      type="button"
      className={cn(
        headerButtonClass,
        icon
          ? "w-8 p-0 [&_svg]:size-[18px]"
          : "px-2.5 [&>svg:first-child]:mr-[5px] [&>svg:first-child]:-ml-1 [&>svg:first-child]:size-[18px]",
        className
      )}
      {...props}
    />
  )
}
