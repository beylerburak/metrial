import { cn } from "@/lib/utils"

/** A site's initial on a small tile, so rows of domains can be told apart at a glance. */
export function SiteMark({
  domain,
  dimmed,
  className,
}: {
  domain: string
  /** The site is not being served (suspended, expired). */
  dimmed?: boolean
  className?: string
}) {
  const initial = domain
    .replace(/^www\./, "")
    .charAt(0)
    .toUpperCase()
  return (
    <span
      aria-hidden
      className={cn(
        "flex size-7 shrink-0 items-center justify-center rounded-lg text-xm font-medium",
        dimmed
          ? "border border-dashed border-gray-alpha-300 text-subtle"
          : "bg-gray-alpha-100 text-foreground",
        className
      )}
    >
      {initial}
    </span>
  )
}
