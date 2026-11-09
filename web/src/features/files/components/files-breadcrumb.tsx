import { ChevronRightIcon, HouseIcon } from "lucide-react"
import { Fragment } from "react"

import { cn } from "@/lib/utils"
import { useMessages } from "@/i18n"

import { crumbs } from "../lib/paths"
import { filesMessages } from "../messages"

type FilesBreadcrumbProps = {
  path: string
  onNavigate: (path: string) => void
}

const crumbClass =
  "inline-flex min-w-0 items-center gap-1.5 rounded-sm px-1.5 py-1 outline-none hover:bg-gray-alpha-100 focus-ring"

/** Home › httpdocs › assets; every segment navigates. */
export function FilesBreadcrumb({ path, onNavigate }: FilesBreadcrumbProps) {
  const t = useMessages(filesMessages)
  const parts = crumbs(path)

  return (
    <nav aria-label="Breadcrumb" className="min-w-0">
      <ol className="flex min-w-0 flex-wrap items-center gap-0.5 text-sm">
        <li>
          <button
            type="button"
            onClick={() => onNavigate("")}
            className={cn(crumbClass, parts.length === 0 && "font-medium")}
            aria-current={parts.length === 0 ? "page" : undefined}
          >
            <HouseIcon className="size-4 text-secondary" strokeWidth={1.5} />
            {t.home}
          </button>
        </li>
        {parts.map((crumb, i) => {
          const last = i === parts.length - 1
          return (
            <Fragment key={crumb.path}>
              <li aria-hidden className="text-subtle">
                <ChevronRightIcon className="size-3.5" />
              </li>
              <li className="min-w-0">
                <button
                  type="button"
                  onClick={() => onNavigate(crumb.path)}
                  className={cn(crumbClass, "max-w-56", last && "font-medium")}
                  aria-current={last ? "page" : undefined}
                >
                  <span className="truncate">{crumb.name}</span>
                </button>
              </li>
            </Fragment>
          )
        })}
      </ol>
    </nav>
  )
}
