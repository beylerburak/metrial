import { ChevronRightIcon } from "lucide-react"
import { Link } from "react-router"

import { useLocalizedPath, useMessages } from "@/i18n"

import { useCurrentPageCrumb, usePageTitleVisible } from "@/lib/page-crumb"
import { cn } from "@/lib/utils"
import { useCurrentNavItem } from "../hooks/use-page-title"
import { workspaceMessages } from "../messages"

/**
 * Header breadcrumb: the nav item (muted, links to its page) › the page's own title
 * (foreground). With no page title the nav item alone is the current crumb: it repeats the
 * title on the page, so it fades in only once that title has scrolled away. Narrow screens have
 * room for one: the parent while the title shows, the page's name after.
 */
export function HeaderBreadcrumb() {
  const { nav, header } = useMessages(workspaceMessages)
  const localize = useLocalizedPath()
  const item = useCurrentNavItem()
  const crumb = useCurrentPageCrumb()
  const titleVisible = usePageTitleVisible()
  if (!item) return null
  const parent = nav[item.key]
  const current = crumb && crumb !== parent ? crumb : undefined
  const repeated = !current && titleVisible

  return (
    <nav
      aria-label={header.breadcrumb}
      className={cn(
        "-mr-1 hstack w-full min-w-0 items-center gap-1.5 overflow-hidden px-1 py-1 whitespace-nowrap transition-opacity duration-150 focus-within:opacity-100",
        repeated && "opacity-0"
      )}
    >
      <div
        className={cn(
          "flex min-w-0 items-center gap-1.5",
          current && !titleVisible && "max-sm:hidden"
        )}
      >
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
        <div
          className={cn(
            "hstack min-w-0 items-center gap-1.5",
            titleVisible && "max-sm:hidden"
          )}
        >
          <ChevronRightIcon
            aria-hidden
            className="size-5 shrink-0 text-subtle max-sm:hidden"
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
