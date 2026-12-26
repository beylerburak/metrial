import { XIcon } from "lucide-react"
import { useState } from "react"

import { GithubMark } from "@/components/brand"
import {
  SidebarHoverControl,
  SidebarNavItem,
  SidebarNavRow,
  sidebarNavLinkClass,
  useSidebar,
} from "@/components/ui/sidebar"
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip"
import { useMessages } from "@/i18n"
import { REPO_URL } from "@/lib/project-links"

import { workspaceMessages } from "../messages"

const STORAGE_KEY = "metrial.star-row.hidden"

function readHidden() {
  try {
    return localStorage.getItem(STORAGE_KEY) === "1"
  } catch {
    return false
  }
}

/**
 * "Star on GitHub" above the account row. Leaves for good (per browser) once it was opened or
 * closed; Help and Tools & Settings › Updates keep the link.
 */
export function StarRow() {
  const { project } = useMessages(workspaceMessages)
  const { state, isMobile } = useSidebar()
  const [hidden, setHidden] = useState(readHidden)
  if (hidden) return null

  const hide = () => {
    setHidden(true)
    try {
      localStorage.setItem(STORAGE_KEY, "1")
    } catch {
      // Private mode or full storage: hidden for this visit only.
    }
  }

  const link = (
    <a
      href={REPO_URL}
      target="_blank"
      rel="noreferrer"
      className={sidebarNavLinkClass}
      onClick={hide}
    >
      <SidebarNavRow
        icon={<GithubMark className="size-4.5" />}
        label={project.star}
      />
    </a>
  )

  return (
    <ul className="mb-1">
      <SidebarNavItem
        control={
          <SidebarHoverControl
            type="button"
            aria-label={project.hideStar}
            onClick={hide}
          >
            <XIcon aria-hidden strokeWidth={1.5} />
          </SidebarHoverControl>
        }
      >
        {state === "collapsed" && !isMobile ? (
          <Tooltip>
            <TooltipTrigger asChild>{link}</TooltipTrigger>
            <TooltipContent side="right">{project.star}</TooltipContent>
          </Tooltip>
        ) : (
          link
        )}
      </SidebarNavItem>
    </ul>
  )
}
