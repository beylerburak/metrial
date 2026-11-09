import * as React from "react"

import { cn } from "@/lib/utils"

/* Textarea (plus the border its form fields always have). */
function Textarea({ className, ...props }: React.ComponentProps<"textarea">) {
  return (
    <textarea
      data-slot="textarea"
      className={cn(
        "flex field-sizing-content min-h-[60px] w-full rounded-[10px] border border-gray-alpha-200 bg-transparent px-3 py-2 text-sm text-foreground transition duration-100 outline-none placeholder:text-subtle hover:border-gray-alpha-300 focus-visible:border-foreground focus-visible:ring-[0.5px] focus-visible:ring-foreground focus-visible:hover:border-foreground disabled:cursor-not-allowed disabled:opacity-50 aria-invalid:border-red-500",
        className
      )}
      {...props}
    />
  )
}

export { Textarea }
