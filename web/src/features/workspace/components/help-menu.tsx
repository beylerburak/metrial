import { PanelLeftIcon, SearchIcon } from "lucide-react"

import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"
import { Kbd } from "@/components/ui/kbd"
import { useSidebar } from "@/components/ui/sidebar"
import { useMessages } from "@/i18n"

import { useCommandMenu } from "../context/command-menu-context"
import { workspaceMessages } from "../messages"
import { HeaderButton } from "./header-button"

function Shortcut({ keys }: { keys: string[] }) {
  return (
    <span className="ml-auto flex gap-0.5">
      {keys.map((key) => (
        <Kbd key={key}>{key}</Kbd>
      ))}
    </span>
  )
}

export function HelpMenu() {
  const { header } = useMessages(workspaceMessages)
  const commandMenu = useCommandMenu()
  const { toggleSidebar } = useSidebar()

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
      </DropdownMenuContent>
    </DropdownMenu>
  )
}
