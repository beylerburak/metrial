import {
  ChevronDownIcon,
  ChevronUpIcon,
  ListFilterIcon,
  Rows3Icon,
  SearchIcon,
  SlidersHorizontalIcon,
  XIcon,
} from "lucide-react"
import type { ReactNode } from "react"

import { Checkbox } from "@/components/ui/checkbox"
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"
import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from "@/components/ui/popover"
import { useMessages } from "@/i18n"
import { cn } from "@/lib/utils"

import { dataViewMessages } from "./messages"

/** List search: h-10 rounded-xl, 20px icon, full width. */
export function DataViewSearch({
  value,
  onChange,
  placeholder,
}: {
  value: string
  onChange: (value: string) => void
  placeholder?: string
}) {
  const t = useMessages(dataViewMessages)
  return (
    <div className="group relative h-10 rounded-xl border bg-background transition-colors focus-within:border-foreground focus-within:ring-[0.5px] focus-within:ring-foreground hover:border-gray-alpha-400 focus-within:hover:border-foreground">
      <SearchIcon
        aria-hidden
        strokeWidth={1.5}
        className="pointer-events-none absolute top-1/2 left-2.5 size-5 -translate-y-1/2 text-subtle group-focus-within:text-foreground"
      />
      <input
        type="search"
        data-hotkey-search
        value={value}
        onChange={(event) => onChange(event.target.value)}
        placeholder={placeholder ?? t.search}
        aria-label={placeholder ?? t.search}
        className="h-full w-full rounded-xl bg-transparent pr-10 pl-9 text-sm font-medium text-foreground outline-none placeholder:text-subtle [&::-webkit-search-cancel-button]:hidden"
      />
      {value ? (
        <button
          type="button"
          onClick={() => onChange("")}
          aria-label={t.clearFilters}
          className="absolute top-1/2 right-2 flex size-6 -translate-y-1/2 items-center justify-center rounded-md text-secondary focus-ring hover:bg-gray-alpha-100 hover:text-foreground"
        >
          <XIcon strokeWidth={1.5} className="size-4" />
        </button>
      ) : null}
    </div>
  )
}

/** Small toolbar button next to the chips ("Filters", "Customize table"). */
export const toolbarButtonClass =
  "inline-flex h-6 shrink-0 items-center gap-1 rounded-lg border border-gray-alpha-200 bg-background px-1.5 text-xs font-medium whitespace-nowrap text-foreground focus-ring transition-colors hover:border-gray-alpha-300 hover:bg-gray-alpha-50 active:bg-gray-alpha-100 data-[state=open]:bg-gray-alpha-50 [&_svg]:size-3.5 [&_svg]:text-secondary"

export function FiltersMenu({
  filters,
  onAdd,
}: {
  filters: { id: string; label: string }[]
  onAdd: (id: string) => void
}) {
  const t = useMessages(dataViewMessages)
  return (
    <DropdownMenu modal={false}>
      <DropdownMenuTrigger className={toolbarButtonClass}>
        <ListFilterIcon strokeWidth={1.5} />
        {t.filters}
      </DropdownMenuTrigger>
      <DropdownMenuContent align="start" size="sm" className="min-w-40">
        {filters.map((filter) => (
          <DropdownMenuItem key={filter.id} onSelect={() => onAdd(filter.id)}>
            {filter.label}
          </DropdownMenuItem>
        ))}
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

export function CustomizeColumns({
  columns,
  order,
  hidden,
  customized,
  onOrder,
  onHidden,
  onReset,
}: {
  columns: { id: string; header: string; hideable: boolean }[]
  order: string[]
  hidden: string[]
  customized: boolean
  onOrder: (order: string[]) => void
  onHidden: (hidden: string[]) => void
  onReset: () => void
}) {
  const t = useMessages(dataViewMessages)
  const byId = new Map(columns.map((c) => [c.id, c]))
  const move = (index: number, by: number) => {
    const next = [...order]
    const [id] = next.splice(index, 1)
    next.splice(index + by, 0, id)
    onOrder(next)
  }

  return (
    <Popover>
      <PopoverTrigger className={toolbarButtonClass}>
        <SlidersHorizontalIcon strokeWidth={1.5} />
        <span className="max-sm:sr-only">{t.customize}</span>
      </PopoverTrigger>
      <PopoverContent align="end" className="w-64 gap-0 p-1">
        <div className="flex h-8 items-center justify-between px-2">
          <span className="text-xm font-medium text-secondary">
            {t.columns}
          </span>
          {customized ? (
            <button
              type="button"
              onClick={onReset}
              className="rounded-md px-1 text-xm font-medium text-secondary focus-ring hover:text-foreground"
            >
              {t.reset}
            </button>
          ) : null}
        </div>
        <ul className="flex flex-col">
          {order.map((id, index) => {
            const column = byId.get(id)
            if (!column) return null
            const shown = !hidden.includes(id)
            return (
              <li
                key={id}
                className="group/col flex h-8 items-center gap-2 rounded-lg pr-1 pl-2 hover:bg-gray-alpha-50"
              >
                <Checkbox
                  size="sm"
                  id={`dv-col-${id}`}
                  checked={shown}
                  disabled={!column.hideable}
                  onCheckedChange={(next) =>
                    onHidden(
                      next ? hidden.filter((h) => h !== id) : [...hidden, id]
                    )
                  }
                />
                <label
                  htmlFor={`dv-col-${id}`}
                  className="min-w-0 flex-1 truncate text-sm"
                >
                  {column.header}
                </label>
                <MoveButton
                  label={t.moveUp}
                  disabled={index === 0}
                  onClick={() => move(index, -1)}
                >
                  <ChevronUpIcon strokeWidth={1.5} className="size-4" />
                </MoveButton>
                <MoveButton
                  label={t.moveDown}
                  disabled={index === order.length - 1}
                  onClick={() => move(index, 1)}
                >
                  <ChevronDownIcon strokeWidth={1.5} className="size-4" />
                </MoveButton>
              </li>
            )
          })}
        </ul>
      </PopoverContent>
    </Popover>
  )
}

function MoveButton({
  label,
  disabled,
  onClick,
  children,
}: {
  label: string
  disabled: boolean
  onClick: () => void
  children: ReactNode
}) {
  return (
    <button
      type="button"
      aria-label={label}
      disabled={disabled}
      onClick={onClick}
      className={cn(
        "flex size-6 items-center justify-center rounded-md text-secondary focus-ring hover:bg-gray-alpha-100 hover:text-foreground disabled:opacity-30",
        "opacity-0 group-hover/col:opacity-100 focus-visible:opacity-100"
      )}
    >
      {children}
    </button>
  )
}

/** "Group by" toolbar button: pick one of the groupings or none. */
export function GroupByMenu({
  options,
  value,
  onChange,
}: {
  options: { id: string; label: string }[]
  value: string | null
  onChange: (id: string | null) => void
}) {
  const t = useMessages(dataViewMessages)
  const active = options.find((o) => o.id === value)
  return (
    <DropdownMenu modal={false}>
      <DropdownMenuTrigger className={toolbarButtonClass}>
        <Rows3Icon strokeWidth={1.5} />
        <span className={active ? undefined : "max-sm:sr-only"}>
          {active ? `${t.groupBy}: ${active.label}` : t.groupBy}
        </span>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" size="sm" className="min-w-40">
        <DropdownMenuRadioGroup
          value={value ?? ""}
          onValueChange={(next) => onChange(next || null)}
        >
          <DropdownMenuRadioItem value="">{t.noGrouping}</DropdownMenuRadioItem>
          {options.map((option) => (
            <DropdownMenuRadioItem key={option.id} value={option.id}>
              {option.label}
            </DropdownMenuRadioItem>
          ))}
        </DropdownMenuRadioGroup>
      </DropdownMenuContent>
    </DropdownMenu>
  )
}
