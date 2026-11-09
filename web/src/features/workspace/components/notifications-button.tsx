import { BellIcon } from "lucide-react"
import { useState } from "react"

import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from "@/components/ui/popover"
import { NotificationsPanel, useNotifications } from "@/features/notifications"
import { useMessages } from "@/i18n"

import { workspaceMessages } from "../messages"
import { HeaderButton } from "./header-button"

/** Bell (outline icon button) with a blue unread dot; the panel lists the latest notifications (polled). */
export function NotificationsButton() {
  const { header } = useMessages(workspaceMessages)
  const [open, setOpen] = useState(false)
  const unread = useNotifications().data?.unread ?? 0

  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <HeaderButton
          icon
          aria-label={
            unread > 0
              ? header.notificationsUnread(unread)
              : header.notifications
          }
        >
          <BellIcon strokeWidth={1.5} />
          {unread > 0 ? (
            <span
              aria-hidden
              className="absolute -top-px right-0 size-2 rounded-full border border-background bg-[#007AFF]"
            />
          ) : null}
        </HeaderButton>
      </PopoverTrigger>
      <PopoverContent
        align="end"
        sideOffset={8}
        className="w-96 gap-0 overflow-hidden rounded-xl p-0"
      >
        <NotificationsPanel onNavigate={() => setOpen(false)} />
      </PopoverContent>
    </Popover>
  )
}
