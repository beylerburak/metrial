import { useRef, useState, type KeyboardEvent, type ReactNode } from "react"
import { ChevronDownIcon } from "lucide-react"

import {
  Command,
  CommandEmpty,
  CommandInput,
  CommandItem,
  CommandList,
  CommandSeparator,
} from "@/components/ui/command"
import { FormValue } from "@/components/ui/form-value"
import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from "@/components/ui/popover"
import { selectTriggerVariants, type SelectSize } from "@/components/ui/select"
import { commonMessages, useMessages } from "@/i18n"
import { matchScore } from "@/lib/search-text"
import { cn } from "@/lib/utils"

export type ComboboxOption = {
  value: string
  label: string
  /** Muted text after the label (an e-mail, a version); searched too. */
  hint?: string
  disabled?: boolean
}

type ComboboxProps = {
  options: ComboboxOption[]
  value?: string
  defaultValue?: string
  onValueChange?: (value: string) => void
  /** First option apart from the list ("None", "All"), above a separator. */
  pinned?: ComboboxOption
  placeholder?: string
  /** Icon before the value. */
  icon?: ReactNode
  id?: string
  name?: string
  required?: boolean
  disabled?: boolean
  size?: SelectSize
  variant?: "outline" | "ghost"
  className?: string
  "aria-label"?: string
  "aria-invalid"?: boolean
}

/**
 * A Select with a search field, for lists that grow (customers, sites, domains, plans). Looks like
 * Select; typing on the closed control opens it with that letter. Short fixed lists use Select.
 */
export function Combobox({
  options,
  value,
  defaultValue = "",
  onValueChange,
  pinned,
  placeholder,
  icon,
  id,
  name,
  required,
  disabled,
  size = "md",
  variant = "outline",
  className,
  ...aria
}: ComboboxProps) {
  const t = useMessages(commonMessages).picker
  const trigger = useRef<HTMLButtonElement>(null)
  const byKeyboard = useRef(false)
  const [open, setOpen] = useState(false)
  const [search, setSearch] = useState("")
  const [inner, setInner] = useState(defaultValue)
  const current = value ?? inner
  const all = pinned ? [pinned, ...options] : options
  const selected = all.find((o) => o.value === current)
  // The label and the hint are both searched.
  const texts = new Map(all.map((o) => [o.value, `${o.label} ${o.hint ?? ""}`]))

  function changeOpen(next: boolean) {
    setOpen(next)
    if (!next) return
    byKeyboard.current = false
    setSearch("")
  }

  function choose(next: string) {
    setInner(next)
    onValueChange?.(next)
    setOpen(false)
  }

  function onKeyDown(event: KeyboardEvent) {
    const typed =
      event.key.length === 1 &&
      event.key !== " " &&
      !event.ctrlKey &&
      !event.metaKey &&
      !event.altKey
    if (!typed && event.key !== "ArrowDown" && event.key !== "ArrowUp") return
    event.preventDefault()
    byKeyboard.current = true
    setOpen(true)
    setSearch(typed ? event.key : "")
  }

  const item = (option: ComboboxOption) => (
    <CommandItem
      key={option.value}
      value={option.value}
      disabled={option.disabled}
      data-checked={option.value === current}
      onSelect={() => choose(option.value)}
    >
      <OptionText option={option} />
    </CommandItem>
  )

  return (
    // Modal: inside a dialog or side peek the list still scrolls with the wheel.
    <Popover modal open={open} onOpenChange={changeOpen}>
      <div className={cn("relative w-full min-w-0", className)}>
        <PopoverTrigger asChild>
          <button
            ref={trigger}
            type="button"
            role="combobox"
            aria-expanded={open}
            id={id}
            disabled={disabled}
            data-slot="combobox-trigger"
            data-placeholder={selected ? undefined : ""}
            onKeyDown={onKeyDown}
            className={cn(selectTriggerVariants({ variant, size }), "gap-2")}
            {...aria}
          >
            {icon}
            <span className="flex min-w-0 flex-1 text-left">
              {selected ? (
                <OptionText option={selected} />
              ) : (
                <span className="truncate">{placeholder}</span>
              )}
            </span>
            <ChevronDownIcon strokeWidth={1.5} className="size-4 opacity-50" />
          </button>
        </PopoverTrigger>
        {name || required ? (
          <FormValue
            name={name}
            value={selected ? current : ""}
            required={required}
            disabled={disabled}
            onFocus={() => trigger.current?.focus()}
          />
        ) : null}
      </div>
      <PopoverContent
        align="start"
        className="w-(--radix-popover-trigger-width) min-w-56 gap-0 rounded-[10px] p-0"
        onOpenAutoFocus={(event) => {
          // On a phone the keyboard would cover the list; it opens on a tap on the field.
          const touch = window.matchMedia("(pointer: coarse)").matches
          if (!touch || byKeyboard.current) return
          event.preventDefault()
          ;(event.currentTarget as HTMLElement).focus()
        }}
      >
        <Command
          defaultValue={current || undefined}
          filter={(key, query) => matchScore(texts.get(key) ?? key, query)}
        >
          <CommandInput
            placeholder={t.search}
            value={search}
            onValueChange={setSearch}
          />
          <CommandList className="max-h-[min(20rem,calc(var(--radix-popover-content-available-height)-2.75rem))]">
            <CommandEmpty>{t.empty}</CommandEmpty>
            {pinned ? item(pinned) : null}
            {pinned && options.length > 0 ? <CommandSeparator /> : null}
            {options.map(item)}
          </CommandList>
        </Command>
      </PopoverContent>
    </Popover>
  )
}

function OptionText({ option }: { option: ComboboxOption }) {
  return (
    <span className="flex min-w-0 flex-1 items-baseline gap-2">
      <span className="truncate">{option.label}</span>
      {option.hint ? (
        // The hint gives way first when the control is narrow.
        <span className="min-w-0 shrink-[999] truncate text-xm text-secondary">
          {option.hint}
        </span>
      ) : null}
    </span>
  )
}
