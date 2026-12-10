import { KeyboardIcon, PanelLeftIcon, SearchIcon } from "lucide-react"

import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"
import { Shortcut } from "@/components/shared/shortcut"
import { useSidebar } from "@/components/ui/sidebar"
import { useMessages } from "@/i18n"

import { useCommandMenu } from "../context/command-menu-context"
import { useShortcutsDialog } from "../context/shortcuts-context"
import { workspaceMessages } from "../messages"
import { HeaderButton } from "./header-button"

export function HelpMenu() {
  const { header } = useMessages(workspaceMessages)
  const commandMenu = useCommandMenu()
  const { toggleSidebar } = useSidebar()
  const shortcutsDialog = useShortcutsDialog()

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
      </DropdownMenuContent>
    </DropdownMenu>
  )
}
