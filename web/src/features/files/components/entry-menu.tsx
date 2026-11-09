import {
  ArchiveIcon,
  CopyIcon,
  DownloadIcon,
  FolderInputIcon,
  FolderOpenIcon,
  KeyRoundIcon,
  PackageOpenIcon,
  PencilIcon,
  SquarePenIcon,
  Trash2Icon,
  type LucideIcon,
} from "lucide-react"
import { Fragment } from "react"

import {
  ContextMenuItem,
  ContextMenuSeparator,
} from "@/components/ui/context-menu"
import {
  DropdownMenuItem,
  DropdownMenuSeparator,
} from "@/components/ui/dropdown-menu"
import { useMessages } from "@/i18n"

import { isTextFile } from "../lib/file-types"
import { isArchive } from "../lib/paths"
import { filesMessages } from "../messages"
import type { FileEntry } from "../types"

export type EntryAction =
  | "open"
  | "edit"
  | "download"
  | "rename"
  | "move"
  | "copy"
  | "chmod"
  | "extract"
  | "archive"
  | "delete"

/** Groups of actions that apply to `targets`; groups are separated in menus. */
export function actionsFor(targets: FileEntry[]): EntryAction[][] {
  if (targets.length === 0) return []
  if (targets.length > 1) {
    return [["download"], ["move", "copy", "archive"], ["delete"]]
  }
  const [entry] = targets
  const first: EntryAction[] = []
  if (entry.kind === "directory") first.push("open")
  if (entry.kind === "file" && isTextFile(entry.name)) first.push("edit")
  if (entry.kind !== "symlink") first.push("download")
  const second: EntryAction[] = ["rename", "move", "copy", "chmod"]
  const third: EntryAction[] = []
  if (entry.kind === "file" && isArchive(entry.name)) third.push("extract")
  third.push("archive")
  const groups: EntryAction[][] = [first, second, third, ["delete"]]
  return groups.filter((g) => g.length > 0)
}

const ICONS: Record<EntryAction, LucideIcon> = {
  open: FolderOpenIcon,
  edit: SquarePenIcon,
  download: DownloadIcon,
  rename: PencilIcon,
  move: FolderInputIcon,
  copy: CopyIcon,
  chmod: KeyRoundIcon,
  extract: PackageOpenIcon,
  archive: ArchiveIcon,
  delete: Trash2Icon,
}

type EntryMenuItemsProps = {
  targets: FileEntry[]
  onAction: (action: EntryAction) => void
  kind: "context" | "dropdown"
}

/** The same items for the row context menu and the row "…" dropdown. */
export function EntryMenuItems({
  targets,
  onAction,
  kind,
}: EntryMenuItemsProps) {
  const t = useMessages(filesMessages).menu
  const Item = kind === "context" ? ContextMenuItem : DropdownMenuItem
  const Separator =
    kind === "context" ? ContextMenuSeparator : DropdownMenuSeparator

  return actionsFor(targets).map((group, i) => (
    <Fragment key={group.join()}>
      {i > 0 ? <Separator /> : null}
      {group.map((action) => {
        const Icon = ICONS[action]
        return (
          <Item
            key={action}
            variant={action === "delete" ? "destructive" : "default"}
            onSelect={() => onAction(action)}
          >
            <Icon />
            {t[action]}
          </Item>
        )
      })}
    </Fragment>
  ))
}
