import { cn } from "@/lib/utils"

/* Skeleton. */
function Skeleton({ className, ...props }: React.ComponentProps<"div">) {
  return (
    <div
      data-slot="skeleton"
      className={cn(
        "block animate-pulse rounded-md bg-gray-alpha-100",
        className
      )}
      {...props}
    />
  )
}

export { Skeleton }
