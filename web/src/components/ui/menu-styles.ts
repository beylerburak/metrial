import { createContext } from "react"
import { cva } from "class-variance-authority"

/*
 * Menu styles (dropdown, context menu, select-like lists). `size` is set once on the menu content and read by every item through
 * MenuSizeContext, like theirs.
 */

export type MenuSize = "2xs" | "xs" | "sm" | "md" | "lg"

export const MenuSizeContext = createContext<MenuSize>("md")

export const menuContentVariants = cva(
  "z-50 bg-popover/90 text-popover-foreground shadow-popover-sm outline-hidden backdrop-blur-sm duration-100 data-[side=bottom]:slide-in-from-top-2 data-[side=left]:slide-in-from-right-2 data-[side=right]:slide-in-from-left-2 data-[side=top]:slide-in-from-bottom-2 data-[state=closed]:animate-out data-[state=closed]:fade-out-0 data-[state=closed]:zoom-out-95 data-[state=open]:animate-in data-[state=open]:fade-in-0 data-[state=open]:zoom-in-95",
  {
    variants: {
      size: {
        "2xs": "min-w-20 rounded-md p-0.5",
        xs: "min-w-24 rounded-lg p-0.5",
        sm: "min-w-28 rounded-lg p-0.5",
        md: "min-w-32 rounded-[10px] p-1",
        lg: "min-w-36 rounded-xl p-1.5",
      },
    },
    defaultVariants: { size: "md" },
  }
)

// md/lg item icons are 18px with an 8px gap (`icon` 18px + `mr-2`); smaller sizes 16px.
const itemBase =
  "relative flex w-full cursor-pointer select-none items-center gap-2 outline-hidden transition-colors focus:bg-gray-alpha-100 focus:text-foreground data-[state=open]:bg-gray-alpha-100 data-disabled:pointer-events-none data-disabled:opacity-50 [&_svg]:pointer-events-none [&_svg]:shrink-0 data-[variant=destructive]:text-error data-[variant=destructive]:focus:text-error"

export const menuItemVariants = cva(itemBase, {
  variants: {
    size: {
      "2xs": "rounded-[5px] px-1 py-1 text-xs [&_svg:not([class*='size-'])]:size-4",
      xs: "rounded-[7px] px-1.5 py-1 text-xm [&_svg:not([class*='size-'])]:size-4",
      sm: "rounded-md px-2 py-1 text-xm [&_svg:not([class*='size-'])]:size-4",
      md: "rounded-lg px-2 py-1.5 text-sm [&_svg:not([class*='size-'])]:size-[18px]",
      lg: "rounded-[9px] px-3 py-2 text-sm [&_svg:not([class*='size-'])]:size-[18px]",
    },
  },
  defaultVariants: { size: "md" },
})

/** Checkbox/radio items: room for the indicator on the left. */
export const menuCheckItemVariants = cva(itemBase, {
  variants: {
    size: {
      "2xs": "rounded-[5px] py-1 pr-1 pl-6 text-xs [&_svg:not([class*='size-'])]:size-4",
      xs: "rounded-[7px] py-1 pr-1.5 pl-7 text-xm [&_svg:not([class*='size-'])]:size-4",
      sm: "rounded-[7px] py-1 pr-2 pl-7 text-xm [&_svg:not([class*='size-'])]:size-4",
      md: "rounded-lg py-1.5 pr-2 pl-8 text-sm [&_svg:not([class*='size-'])]:size-4",
      lg: "rounded-[9px] py-2 pr-3 pl-9 text-sm [&_svg:not([class*='size-'])]:size-4",
    },
  },
  defaultVariants: { size: "md" },
})

export const menuLabelVariants = cva(
  "cursor-default font-medium tracking-[-0.0125em] text-secondary",
  {
    variants: {
      size: {
        "2xs": "px-1 py-0.5 text-xs",
        xs: "px-1.5 py-0.5 text-xs",
        sm: "px-2 py-0.5 text-xm",
        md: "px-2 py-1 text-xm",
        lg: "px-3 py-1.5 text-sm",
      },
    },
    defaultVariants: { size: "md" },
  }
)

export const menuSeparatorVariants = cva("h-px bg-gray-75", {
  variants: {
    size: {
      "2xs": "-mx-0.5 my-0.5",
      xs: "-mx-0.5 my-0.5",
      sm: "-mx-0.5 my-0.5",
      md: "-mx-1 my-1",
      lg: "-mx-1.5 my-1.5",
    },
  },
  defaultVariants: { size: "md" },
})

/** Radio dot size inside the indicator box. */
export const menuRadioDotVariants = cva(
  "flex shrink-0 items-center justify-center",
  {
    variants: {
      size: {
        "2xs": "h-2 w-2",
        xs: "h-2.5 w-2.5",
        sm: "h-2.5 w-2.5",
        md: "h-3 w-3",
        lg: "h-3 w-3",
      },
    },
    defaultVariants: { size: "md" },
  }
)

export const menuShortcutClass = "ml-auto pl-4 text-xs text-subtle"
