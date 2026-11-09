import { cva, type VariantProps } from "class-variance-authority"
import type { ComponentProps } from "react"

import { cn } from "@/lib/utils"

const iconTileVariants = cva(
  "flex items-center justify-center border [&_svg]:stroke-[1.5]",
  {
    variants: {
      size: {
        /** 36px tile in panel headers. */
        sm: "size-9 shrink-0 rounded-[10px] border-gray-alpha-200 shadow-xs [&_svg]:size-[1.125rem]",
        /** 44px tile above empty-state copy. */
        lg: "size-12 rounded-xl border-transparent bg-background shadow-natural-xs [&_svg]:size-5",
      },
    },
    defaultVariants: { size: "sm" },
  }
)

/** Bordered box that frames an icon. */
export function IconTile({
  size,
  className,
  ...props
}: ComponentProps<"div"> & VariantProps<typeof iconTileVariants>) {
  return (
    <div className={cn(iconTileVariants({ size }), className)} {...props} />
  )
}
