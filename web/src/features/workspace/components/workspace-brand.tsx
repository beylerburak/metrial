import { Link } from "react-router"

import { LogoMark } from "@/components/brand"
import { useLocalizedPath } from "@/i18n"

/**
 * Mark and name in the sidebar's top row, on the nav icons' axis. On the collapsed rail only
 * the mark stays; the name fades like the nav labels.
 */
export function WorkspaceBrand() {
  const localize = useLocalizedPath()

  return (
    <div className="flex">
      <Link
        to={localize("/")}
        aria-label="Metrial"
        className="flex translate-x-[7px] items-center rounded-md focus-ring transition-transform duration-150 group-aria-expanded/sidebar:translate-x-[7px]"
      >
        <span className="flex h-[18px] items-center gap-2 text-foreground">
          <LogoMark className="size-[18px]" />
          <span className="text-md leading-none font-semibold tracking-[-0.01em] opacity-0 transition-opacity duration-150 group-aria-expanded/sidebar:opacity-100">
            Metrial
          </span>
        </span>
      </Link>
    </div>
  )
}
