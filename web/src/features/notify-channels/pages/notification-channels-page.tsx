import { PlusIcon } from "lucide-react"
import { useState } from "react"

import { Page } from "@/components/shared/page"
import { Button } from "@/components/ui/button"
import { useMessages } from "@/i18n"

import { ChannelDialog } from "../components/channel-dialog"
import { ChannelsTable } from "../components/channels-table"
import { useChannels } from "../hooks/use-channels"
import { channelsMessages } from "../messages"

export function NotificationChannelsPage() {
  const t = useMessages(channelsMessages)
  const query = useChannels()
  const [creating, setCreating] = useState(false)

  return (
    <Page
      title={t.title}
      description={t.intro}
      actions={
        <Button onClick={() => setCreating(true)}>
          <PlusIcon />
          {t.add}
        </Button>
      }
    >
      <ChannelsTable query={query} onCreate={() => setCreating(true)} />
      <ChannelDialog
        open={creating}
        channel={null}
        onClose={() => setCreating(false)}
      />
    </Page>
  )
}
