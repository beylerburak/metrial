import { cn } from "@/lib/utils"

/** Hues without a meaning of their own (red, amber and green are states). */
const TINTS = [
  "bg-blue-100 text-blue-900",
  "bg-purple-100 text-purple-900",
  "bg-teal-100 text-teal-900",
  "bg-pink-100 text-pink-900",
  "bg-indigo-100 text-indigo-900",
  "bg-cyan-100 text-cyan-900",
]

/** The same domain always gets the same hue. */
function tint(domain: string) {
  let hash = 0
  for (const char of domain) hash = (hash * 31 + char.charCodeAt(0)) >>> 0
  return TINTS[hash % TINTS.length]
}

/** A site's initial on a small tile, so rows of domains can be told apart at a glance. */
export function SiteMark({
  domain,
  dimmed,
  tinted,
  className,
}: {
  domain: string
  /** The site is not being served (suspended, expired). */
  dimmed?: boolean
  /** A hue of its own, where the mark alone has to tell sites apart. */
  tinted?: boolean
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
          : tinted
            ? tint(domain)
            : "bg-gray-alpha-100 text-foreground",
        className
      )}
    >
      {initial}
    </span>
  )
}
