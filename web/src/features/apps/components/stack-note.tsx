import { LayersIcon } from "lucide-react"

import { DetailPeek } from "@/components/shared/detail-peek"
import { Callout } from "@/components/shared/callout"
import { useMessages } from "@/i18n"
import { siteName } from "@/lib/project-name"

import { appsMessages } from "../messages"
import type { App } from "../types"

/** Runtime peek of a domain served by a compose stack: the node/container settings don't apply. */
export function StackNote({
  app,
  open,
  onOpenChange,
}: {
  app: App
  open: boolean
  onOpenChange: (open: boolean) => void
}) {
  const t = useMessages(appsMessages)
  if (!app.stack) return null
  return (
    <DetailPeek
      open={open}
      onOpenChange={onOpenChange}
      icon={LayersIcon}
      title={t.peek.title(siteName(app.domain))}
      description={t.stackNote.description}
    >
      <Callout icon={LayersIcon} lead={t.stackNote.lead(app.stack.stack)}>
        {t.stackNote.body(app.stack.service, app.stack.container_port)}
      </Callout>
    </DetailPeek>
  )
}
