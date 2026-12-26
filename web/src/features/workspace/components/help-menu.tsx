import {
  BugIcon,
  CircleArrowUpIcon,
  KeyboardIcon,
  PanelLeftIcon,
  SearchIcon,
} from "lucide-react"
import { Link } from "react-router"

import { GithubMark } from "@/components/brand"
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"
import { Shortcut } from "@/components/shared/shortcut"
import { useSidebar } from "@/components/ui/sidebar"
import { useIsAdmin } from "@/features/auth"
import { useLocalizedPath, useMessages } from "@/i18n"
import { NEW_ISSUE_URL, REPO_URL } from "@/lib/project-links"

import { useCommandMenu } from "../context/command-menu-context"
import { useShortcutsDialog } from "../context/shortcuts-context"
import { workspaceMessages } from "../messages"
import { HeaderButton } from "./header-button"

export function HelpMenu() {
  const { header, project } = useMessages(workspaceMessages)
  const commandMenu = useCommandMenu()
  const { toggleSidebar } = useSidebar()
  const shortcutsDialog = useShortcutsDialog()
  const isAdmin = useIsAdmin()
  const localize = useLocalizedPath()

  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <HeaderButton>{header.help}</HeaderButton>
      </DropdownMenuTrigger>
      <DropdownMenuContent
        align="end"
        sideOffset={8}
        className="w-72 rounded-xl p-1 [&_[role=menuitem]]:whitespace-nowrap"
      >
        <DropdownMenuLabel className="px-3 text-caption font-normal text-muted-foreground">
          {header.shortcuts}
        </DropdownMenuLabel>
        <DropdownMenuItem
          className="h-8 rounded-lg px-3"
          onSelect={commandMenu.open}
        >
          <SearchIcon />
          {header.shortcutSearch}
          <Shortcut keys={["⌘", "K"]} />
        </DropdownMenuItem>
        <DropdownMenuItem
          className="h-8 rounded-lg px-3"
          onSelect={toggleSidebar}
        >
          <PanelLeftIcon />
          {header.shortcutSidebar}
          <Shortcut keys={["⌘", "B"]} />
        </DropdownMenuItem>
        <DropdownMenuItem
          className="h-8 rounded-lg px-3"
          onSelect={shortcutsDialog.open}
        >
          <KeyboardIcon />
          {header.shortcutsAll}
          <Shortcut keys={["?"]} />
        </DropdownMenuItem>
        {isAdmin ? (
          <>
            <DropdownMenuSeparator />
            <DropdownMenuItem className="h-8 rounded-lg px-3" asChild>
              <Link to={localize("/settings/updates")}>
                <CircleArrowUpIcon />
                {header.whatsNew}
              </Link>
            </DropdownMenuItem>
            <DropdownMenuItem className="h-8 rounded-lg px-3" asChild>
              <a href={NEW_ISSUE_URL} target="_blank" rel="noreferrer">
                <BugIcon />
                {project.report}
              </a>
            </DropdownMenuItem>
            <DropdownMenuItem className="h-8 rounded-lg px-3" asChild>
              <a href={REPO_URL} target="_blank" rel="noreferrer">
                <GithubMark className="size-4.5" />
                {project.star}
              </a>
            </DropdownMenuItem>
          </>
        ) : null}
      </DropdownMenuContent>
    </DropdownMenu>
  )
}
