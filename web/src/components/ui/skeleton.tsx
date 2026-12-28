import { cn } from "@/lib/utils"

/* Skeleton. Invisible for its first 200ms: a fast answer must not flash a placeholder. */
function Skeleton({ className, ...props }: React.ComponentProps<"div">) {
  return (
    <div
      data-slot="skeleton"
      className={cn(
        "block animate-skeleton rounded-md bg-gray-alpha-100",
        className
      )}
      {...props}
    />
  )
}

export { Skeleton }
