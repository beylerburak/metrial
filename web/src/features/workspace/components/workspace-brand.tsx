import { Link } from "react-router"

import { useLocalizedPath } from "@/i18n"

/**
 * Wordmark in the sidebar's top row (logo slot: 18px tall, nudged 8px in, 11px on
 * the collapsed rail). On the rail only the "M" stays; the rest fades like the nav labels.
 */
export function WorkspaceBrand() {
  const localize = useLocalizedPath()

  return (
    <div className="flex">
      <Link
        to={localize("/")}
        aria-label="Metrial"
        className="flex translate-x-[11px] items-center rounded-md focus-ring transition-transform duration-150 group-aria-expanded/sidebar:translate-x-2"
      >
        <span className="flex h-[18px] items-center text-[1.1875rem] leading-none font-bold tracking-[-0.03em] text-foreground">
          M
          <span className="opacity-0 transition-opacity duration-150 group-aria-expanded/sidebar:opacity-100">
            etrial
          </span>
        </span>
      </Link>
    </div>
  )
}
