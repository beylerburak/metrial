import { Shortcut } from "@/components/shared/shortcut"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import { useMessages } from "@/i18n"

import { workspaceMessages } from "../messages"

function Group({
  title,
  rows,
}: {
  title: string
  rows: { label: string; keys: string[] }[]
}) {
  return (
    <section className="flex flex-col gap-1">
      <h3 className="text-caption font-normal text-muted-foreground">
        {title}
      </h3>
      <ul>
        {rows.map((row) => (
          <li key={row.label} className="flex h-8 items-center text-sm">
            {row.label}
            <Shortcut keys={row.keys} />
          </li>
        ))}
      </ul>
    </section>
  )
}

/** The "Keyboard shortcuts" list, opened with `?` or from the Help menu. */
export function ShortcutsDialog({
  open,
  onOpenChange,
}: {
  open: boolean
  onOpenChange: (open: boolean) => void
}) {
  const { shortcutsDialog: t } = useMessages(workspaceMessages)
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-md">
        <DialogHeader>
          <DialogTitle>{t.title}</DialogTitle>
          <DialogDescription>{t.description}</DialogDescription>
        </DialogHeader>
        <Group
          title={t.general}
          rows={[
            { label: t.search, keys: ["⌘", "K"] },
            { label: t.sidebar, keys: ["⌘", "B"] },
            { label: t.filter, keys: ["/"] },
            { label: t.list, keys: ["?"] },
          ]}
        />
        <Group
          title={t.subscription}
          rows={[
            { label: t.tabs, keys: ["1", "–", "9"] },
            { label: t.closePanel, keys: ["Esc"] },
          ]}
        />
      </DialogContent>
    </Dialog>
  )
}
