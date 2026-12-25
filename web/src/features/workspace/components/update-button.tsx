import { CircleArrowUpIcon } from "lucide-react"
import { Link } from "react-router"

import { useUpdates, useUpdateWatch } from "@/features/updates"
import { useLocalizedPath, useMessages } from "@/i18n"
import { cn } from "@/lib/utils"

import { workspaceMessages } from "../messages"
import { headerButtonClass } from "./header-button"

/**
 * Admins only: "Update 0.2.0" left of the status pill while a newer version exists, the icon
 * alone on narrow screens. Also follows a running update on every page.
 */
export function UpdateButton() {
  const { header } = useMessages(workspaceMessages)
  const localize = useLocalizedPath()
  const { data } = useUpdates()
  useUpdateWatch(data)

  if (!data?.available || !data.latest) return null
  const label = header.update(data.latest.version)

  return (
    <Link
      to={localize("/settings/updates")}
      aria-label={label}
      className={cn(
        headerButtonClass,
        "w-8 lg:w-auto lg:px-2.5 [&>svg]:size-[18px] lg:[&>svg]:mr-[5px] lg:[&>svg]:-ml-1"
      )}
    >
      <CircleArrowUpIcon aria-hidden strokeWidth={1.5} />
      <span className="hidden lg:inline">{label}</span>
    </Link>
  )
}
