import { ChevronRightIcon } from "lucide-react"
import { Link } from "react-router"

import { useLocalizedPath, useMessages } from "@/i18n"

import { useCurrentPageCrumb } from "@/lib/page-crumb"
import { useCurrentNavItem } from "../hooks/use-page-title"
import { workspaceMessages } from "../messages"

/**
 * Header breadcrumb: the nav item (muted, links to its page) › the page's own title
 * (foreground). With no page title the nav item alone is the current crumb.
 */
export function HeaderBreadcrumb() {
  const { nav, header } = useMessages(workspaceMessages)
  const localize = useLocalizedPath()
  const item = useCurrentNavItem()
  const crumb = useCurrentPageCrumb()
  if (!item) return null
  const parent = nav[item.key]
  const current = crumb && crumb !== parent ? crumb : undefined

  return (
    <nav
      aria-label={header.breadcrumb}
      className="-mr-1 hstack w-full min-w-0 items-center gap-1.5 overflow-hidden px-1 py-1 whitespace-nowrap"
    >
      <div className="flex min-w-0 items-center gap-1.5">
        <Link
          to={localize(item.path)}
          className="flex min-w-0 rounded-md focus-ring outline-hidden"
          aria-current={current ? undefined : "page"}
        >
          <p
            className={
              current
                ? "truncate text-sm font-medium text-secondary hover:text-gray-950"
                : "truncate text-sm font-medium text-foreground hover:text-gray-950"
            }
          >
            {parent}
          </p>
        </Link>
      </div>
      {current ? (
        <div className="hstack shrink-0 items-center gap-1.5">
          <ChevronRightIcon
            aria-hidden
            className="size-5 shrink-0 text-subtle"
            strokeWidth={1.33}
          />
          <p
            aria-current="page"
            className="truncate text-sm font-medium text-foreground"
          >
            {current}
          </p>
        </div>
      ) : null}
    </nav>
  )
}
