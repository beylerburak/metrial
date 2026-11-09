import { cn } from "@/lib/utils"
import { Loader2Icon } from "lucide-react"

import { commonMessages, useMessages } from "@/i18n"

function Spinner({ className, ...props }: React.ComponentProps<"svg">) {
  const label = useMessages(commonMessages).loading
  return (
    <Loader2Icon
      data-slot="spinner"
      role="status"
      aria-label={label}
      className={cn("size-4 animate-spin", className)}
      {...props}
    />
  )
}

export { Spinner }
