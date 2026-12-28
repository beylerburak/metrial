import { StarIcon, XIcon } from "lucide-react"
import { useEffect, useState } from "react"

import {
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
import { GithubMark } from "@/components/brand"
import { useMessages } from "@/i18n"
import { REPO_URL } from "@/lib/project-links"

import { workspaceMessages } from "../messages"
import { StarConstellation } from "./star-constellation"

const STORAGE_KEY = "metrial.star-row.hidden"
const THANKS_MS = 3500

function readHidden() {
  try {
    return localStorage.getItem(STORAGE_KEY) === "1"
  } catch {
    return false
  }
}

/**
 * The invitation to star the project: Metrial's M as a constellation that misses one star, which
 * lights up under the pointer. Opening GitHub completes it; back on this tab it says thanks and
 * leaves for good (per browser), as it does when closed. Help and Updates keep the link.
 */
export function StarRow() {
  const { project: t } = useMessages(workspaceMessages)
  const { state, isMobile } = useSidebar()
  const [stage, setStage] = useState<"asking" | "thanks" | "gone">(() =>
    readHidden() ? "gone" : "asking"
  )

  // The thanks waits for the user to come back from the GitHub tab.
  useEffect(() => {
    if (stage !== "thanks") return
    let timer: number | undefined
    const start = () => {
      if (document.visibilityState !== "visible") return
      window.clearTimeout(timer)
      timer = window.setTimeout(() => setStage("gone"), THANKS_MS)
    }
    start()
    document.addEventListener("visibilitychange", start)
    return () => {
      window.clearTimeout(timer)
      document.removeEventListener("visibilitychange", start)
    }
  }, [stage])

  if (stage === "gone") return null

  const leave = (next: "thanks" | "gone") => {
    setStage(next)
    try {
      localStorage.setItem(STORAGE_KEY, "1")
    } catch {
      // Private mode or full storage: hidden for this visit only.
    }
  }
  const thanks = stage === "thanks"
  const linkProps = {
    href: REPO_URL,
    target: "_blank",
    rel: "noreferrer",
    onClick: () => leave("thanks"),
  }

  if (state === "collapsed" && !isMobile) {
    return (
      <ul>
        <SidebarNavItem>
          <Tooltip>
            <TooltipTrigger asChild>
              <a
                {...linkProps}
                aria-label={t.star}
                className={sidebarNavLinkClass}
              >
                <SidebarNavRow
                  icon={
                    <StarIcon
                      aria-hidden
                      size={18}
                      strokeWidth={1.5}
                      className="transition-all duration-300 group-hover/navitem:scale-110 group-hover/navitem:rotate-[72deg] group-hover/navitem:fill-amber-400 group-hover/navitem:text-amber-500 motion-reduce:transition-none"
                    />
                  }
                  label={t.star}
                />
              </a>
            </TooltipTrigger>
            <TooltipContent side="right">{t.star}</TooltipContent>
          </Tooltip>
        </SidebarNavItem>
      </ul>
    )
  }

  return (
    <div className="group/card relative mb-1 [@media(max-height:560px)]:hidden">
      <a
        {...linkProps}
        className="group/star flex items-center gap-3 rounded-xl border border-gray-alpha-150 bg-background px-3 py-2.5 focus-ring transition-colors hover:border-gray-alpha-300"
      >
        <StarConstellation lit={thanks} className="h-10 w-11 shrink-0" />
        <span className="flex min-w-0 flex-col" aria-live="polite">
          <span className="truncate text-xm leading-[18px] font-medium text-foreground">
            {thanks ? t.starThanks : t.starMissing}
          </span>
          <span className="truncate text-xs leading-4 text-secondary">
            {thanks ? t.starThanksHint : <WithGithubMark text={t.starHint} />}
          </span>
        </span>
      </a>
      {thanks ? null : (
        <button
          type="button"
          aria-label={t.hideStar}
          onClick={() => leave("gone")}
          className="absolute top-1 right-1 center size-5 rounded-md text-subtle opacity-0 focus-ring transition-opacity group-hover/card:opacity-100 hover:bg-gray-alpha-100 hover:text-foreground focus-visible:opacity-100 [@media(hover:none)]:opacity-100"
        >
          <XIcon aria-hidden className="size-3" strokeWidth={1.75} />
        </button>
      )}
    </div>
  )
}

/** The text with GitHub's mark right before its name, in the line like a letter. */
function WithGithubMark({ text }: { text: string }) {
  const [before, after = ""] = text.split("GitHub")
  return (
    <>
      {before}
      <span className="font-medium whitespace-nowrap text-foreground">
        <GithubMark className="mr-1 inline size-3 align-[-1.5px]" />
        GitHub
      </span>
      {after}
    </>
  )
}
