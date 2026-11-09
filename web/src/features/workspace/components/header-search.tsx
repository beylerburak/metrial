import { SearchIcon } from "lucide-react"

import { useMessages } from "@/i18n"

import { useCommandMenu } from "../context/command-menu-context"
import { workspaceMessages } from "../messages"
import { HeaderButton } from "./header-button"

/** Header button that opens the ⌘K command menu. */
export function HeaderSearch() {
  const commandMenu = useCommandMenu()
  const { search } = useMessages(workspaceMessages)

  return (
    <HeaderButton
      onClick={commandMenu.open}
      aria-keyshortcuts="Meta+K Control+K"
      aria-label={search.title}
    >
      <SearchIcon aria-hidden strokeWidth={1.5} />
      {search.short}
      <span aria-hidden className="ml-2 text-subtle">
        ⌘K
      </span>
    </HeaderButton>
  )
}
