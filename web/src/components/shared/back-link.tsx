import { ArrowLeftIcon } from "lucide-react"
import { Link } from "react-router"

/** Small muted link above a detail page's title, back to its list. */
export function BackLink({ to, children }: { to: string; children: string }) {
  return (
    <Link
      to={to}
      className="-mb-1 inline-flex w-fit items-center gap-1.5 rounded-xs text-sm font-medium text-secondary focus-ring transition-colors hover:text-gray-950"
    >
      <ArrowLeftIcon className="size-4" strokeWidth={1.5} />
      {children}
    </Link>
  )
}
