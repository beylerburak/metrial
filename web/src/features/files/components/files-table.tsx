import { CornerLeftUpIcon, EllipsisIcon } from "lucide-react"

import { Button } from "@/components/ui/button"
import { Checkbox } from "@/components/ui/checkbox"
import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuTrigger,
} from "@/components/ui/context-menu"
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"
import { INTL_LOCALES, useLocale, useMessages } from "@/i18n"
import { cn } from "@/lib/utils"

import type { Selection } from "../hooks/use-selection"
import { entryIcon } from "../lib/file-types"
import { formatBytes, modeOctal, modeString } from "../lib/format"
import { filesMessages } from "../messages"
import type { FileEntry } from "../types"
import { EntryMenuItems, type EntryAction } from "./entry-menu"

type FilesTableProps = {
  entries: FileEntry[]
  selection: Selection
  /** Shows a ".." row that opens the parent folder. */
  onParent?: () => void
  onOpen: (entry: FileEntry) => void
  onAction: (action: EntryAction, targets: FileEntry[]) => void
  /** Narrow pane (editor open next to it): only name, size and the menu. */
  compact?: boolean
  /** Name of the file open in the editor, highlighted. */
  active?: string | null
  /** No row menu: the listing only. */
  readOnly?: boolean
}

// Table header and cells (docs/ui.md "Table"), sticky inside the pane.
const head =
  "sticky top-0 z-10 h-9 border-b border-gray-alpha-150 bg-background px-2 text-left text-xs font-normal whitespace-nowrap text-secondary"
const cell = "px-2 py-1.5 whitespace-nowrap"

export function FilesTable({
  entries,
  selection,
  onParent,
  onOpen,
  onAction,
  compact = false,
  active = null,
  readOnly = false,
}: FilesTableProps) {
  const t = useMessages(filesMessages)
  const locale = INTL_LOCALES[useLocale()]
  const dates = new Intl.DateTimeFormat(locale, {
    dateStyle: "medium",
    timeStyle: "short",
  })
  const { selected } = selection
  const all = entries.length > 0 && selected.size === entries.length
  const some = selected.size > 0 && !all
  const targetsFor = (entry: FileEntry) =>
    selected.has(entry.name)
      ? entries.filter((e) => selected.has(e.name))
      : [entry]

  return (
    <table className="w-full text-sm" aria-multiselectable="true">
      <thead>
        <tr>
          <th className={cn(head, "w-10 pr-0 pl-3")}>
            <Checkbox
              checked={all ? true : some ? "indeterminate" : false}
              onCheckedChange={(on) =>
                on ? selection.selectAll() : selection.clear()
              }
              aria-label={t.selectAll}
              disabled={entries.length === 0}
            />
          </th>
          <th className={head}>{t.columns.name}</th>
          <th className={cn(head, "w-24 text-right")}>{t.columns.size}</th>
          {compact ? null : (
            <>
              <th className={cn(head, "hidden w-48 md:table-cell")}>
                {t.columns.modified}
              </th>
              <th className={cn(head, "hidden w-36 lg:table-cell")}>
                {t.columns.permissions}
              </th>
            </>
          )}
          <th className={cn(head, "w-12 pr-3")}>
            <span className="sr-only">{t.toolbar.more}</span>
          </th>
        </tr>
      </thead>
      <tbody>
        {onParent ? (
          <tr
            className="cursor-default border-b border-gray-alpha-150 text-secondary hover:bg-gray-alpha-50"
            onDoubleClick={onParent}
          >
            <td className={cn(cell, "pl-3")} />
            <td className={cell} colSpan={compact ? 3 : 5}>
              <button
                type="button"
                onClick={onParent}
                className="inline-flex items-center gap-2.5 rounded-xs focus-ring outline-none hover:text-foreground"
                aria-label={t.parentFolder}
              >
                <CornerLeftUpIcon className="size-4" strokeWidth={1.5} />
                ..
              </button>
            </td>
          </tr>
        ) : null}
        {entries.map((entry, index) => {
          const Icon = entryIcon(entry)
          const isSelected = selected.has(entry.name)
          const isActive = active === entry.name
          const folder = entry.kind === "directory"
          return (
            <ContextMenu
              key={entry.name}
              onOpenChange={(open) => open && selection.focus(index)}
            >
              <ContextMenuTrigger asChild>
                <tr
                  data-name={entry.name}
                  aria-selected={isSelected}
                  className={cn(
                    "cursor-default border-b border-gray-alpha-150 select-none last:border-b-0 hover:bg-gray-alpha-50",
                    isActive && "bg-gray-alpha-50",
                    isSelected && "bg-gray-alpha-100 hover:bg-gray-alpha-100"
                  )}
                  onClick={(event) => selection.click(index, event)}
                  onDoubleClick={() => onOpen(entry)}
                >
                  <td
                    className={cn(cell, "pr-0 pl-3")}
                    onClick={(e) => e.stopPropagation()}
                  >
                    <Checkbox
                      checked={isSelected}
                      onClick={(event) => {
                        event.preventDefault()
                        selection.toggle(index, event.shiftKey)
                      }}
                      aria-label={t.selectRow(entry.name)}
                    />
                  </td>
                  <td className={cn(cell, "w-full max-w-0")}>
                    <span className="flex min-w-0 items-center gap-2.5">
                      <Icon
                        strokeWidth={1.5}
                        className={cn(
                          "size-[18px] shrink-0",
                          folder ? "text-foreground" : "text-secondary"
                        )}
                        aria-hidden
                      />
                      <button
                        type="button"
                        className={cn(
                          "min-w-0 truncate rounded-xs text-left text-foreground focus-ring outline-none hover:underline",
                          isActive && "font-medium"
                        )}
                        onClick={(event) => {
                          event.stopPropagation()
                          if (
                            event.shiftKey ||
                            event.metaKey ||
                            event.ctrlKey
                          ) {
                            selection.click(index, event)
                          } else {
                            onOpen(entry)
                          }
                        }}
                        onDoubleClick={(e) => e.stopPropagation()}
                      >
                        {entry.name}
                      </button>
                      {entry.symlink_target ? (
                        <span className="truncate text-xs text-secondary">
                          → {entry.symlink_target}
                        </span>
                      ) : null}
                    </span>
                  </td>
                  <td
                    className={cn(
                      cell,
                      "text-right text-secondary tabular-nums"
                    )}
                  >
                    {folder ? "—" : formatBytes(entry.size, locale)}
                  </td>
                  {compact ? null : (
                    <>
                      <td
                        className={cn(
                          cell,
                          "hidden text-secondary md:table-cell"
                        )}
                      >
                        {entry.modified_unix
                          ? dates.format(new Date(entry.modified_unix * 1000))
                          : "—"}
                      </td>
                      <td
                        className={cn(
                          cell,
                          "hidden font-mono text-xs text-gray-alpha-700 lg:table-cell"
                        )}
                        title={modeOctal(entry.mode)}
                      >
                        {modeString(entry)}
                      </td>
                    </>
                  )}
                  <td
                    className={cn(cell, "py-0 pr-3 text-right")}
                    onClick={(e) => e.stopPropagation()}
                  >
                    {readOnly ? null : (
                      <DropdownMenu
                        onOpenChange={(open) => open && selection.focus(index)}
                      >
                        <DropdownMenuTrigger asChild>
                          <Button
                            variant="ghost"
                            size="icon-2xs"
                            aria-label={t.rowActions(entry.name)}
                          >
                            <EllipsisIcon />
                          </Button>
                        </DropdownMenuTrigger>
                        <DropdownMenuContent align="end" className="w-48">
                          <EntryMenuItems
                            kind="dropdown"
                            targets={targetsFor(entry)}
                            onAction={(action) =>
                              onAction(action, targetsFor(entry))
                            }
                          />
                        </DropdownMenuContent>
                      </DropdownMenu>
                    )}
                  </td>
                </tr>
              </ContextMenuTrigger>
              {readOnly ? null : (
                <ContextMenuContent className="w-48">
                  <EntryMenuItems
                    kind="context"
                    targets={targetsFor(entry)}
                    onAction={(action) => onAction(action, targetsFor(entry))}
                  />
                </ContextMenuContent>
              )}
            </ContextMenu>
          )
        })}
      </tbody>
    </table>
  )
}
