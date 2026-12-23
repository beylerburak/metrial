import { useState } from "react"

import { Button } from "@/components/ui/button"
import { Checkbox } from "@/components/ui/checkbox"
import {
  Command,
  CommandEmpty,
  CommandInput,
  CommandItem,
  CommandList,
  CommandSeparator,
} from "@/components/ui/command"
import { DatePicker } from "@/components/ui/date-picker"
import { Label } from "@/components/ui/label"
import { useMessages } from "@/i18n"

import { DATE_PRESETS, type DatePreset } from "./filtering"
import { FilterChip } from "./filter-chip"
import { dataViewMessages } from "./messages"
import type { DataViewFilter, FilterOption } from "./types"

/** Short text of a date filter value, for the chip. */
function dateLabel(value: string, t: (typeof dataViewMessages)["en"]): string {
  if ((DATE_PRESETS as readonly string[]).includes(value)) {
    return t.date[value as DatePreset]
  }
  const [from, to] = value.split("..")
  return [from || "…", to || "…"].join(" – ")
}

/** One filter as a chip: + label, then the selected values; a popover to pick. */
export function DataViewFilterChip<T>({
  filter,
  options,
  selected,
  onChange,
}: {
  filter: DataViewFilter<T>
  options: FilterOption[]
  selected: string[]
  onChange: (values: string[]) => void
}) {
  const t = useMessages(dataViewMessages)

  let value: string | null = null
  if (selected.length) {
    if (filter.kind === "date") {
      value = dateLabel(selected[0], t)
    } else {
      const labels = selected.map(
        (v) => options.find((o) => o.value === v)?.label ?? v
      )
      value =
        labels.length > 2
          ? `${labels.slice(0, 2).join(", ")} ${t.more(labels.length - 2)}`
          : labels.join(", ")
    }
  }

  return (
    <FilterChip
      label={filter.label}
      value={value}
      clearLabel={t.clearFilter(filter.label)}
      onClear={() => onChange([])}
      contentClassName={filter.kind === "date" ? "w-72" : "w-60"}
    >
      {(close) =>
        filter.kind === "date" ? (
          <DateRangeOptions
            value={selected[0]}
            onChange={(next) => {
              onChange(next ? [next] : [])
              close()
            }}
          />
        ) : (
          <SelectOptions
            options={options}
            selected={selected}
            single={filter.single}
            onChange={(next) => {
              onChange(next)
              if (filter.single) close()
            }}
          />
        )
      }
    </FilterChip>
  )
}

function SelectOptions({
  options,
  selected,
  single,
  onChange,
}: {
  options: FilterOption[]
  selected: string[]
  single?: boolean
  onChange: (values: string[]) => void
}) {
  const t = useMessages(dataViewMessages)
  const toggle = (value: string) => {
    if (single) return onChange(selected[0] === value ? [] : [value])
    onChange(
      selected.includes(value)
        ? selected.filter((v) => v !== value)
        : [...selected, value]
    )
  }

  return (
    <Command>
      {options.length > 7 ? (
        <CommandInput placeholder={t.searchOptions} />
      ) : null}
      <CommandList>
        <CommandEmpty>{t.noOptions}</CommandEmpty>
        {options.map((option) => {
          const checked = selected.includes(option.value)
          return (
            <CommandItem
              key={option.value}
              value={`${option.label} ${option.value}`}
              data-checked={single ? checked : undefined}
              onSelect={() => toggle(option.value)}
            >
              {single ? null : (
                <Checkbox
                  size="sm"
                  checked={checked}
                  tabIndex={-1}
                  aria-hidden
                  className="pointer-events-none"
                />
              )}
              {option.icon}
              <span className="truncate">{option.label}</span>
            </CommandItem>
          )
        })}
        {selected.length > 0 && !single ? (
          <>
            <CommandSeparator />
            <CommandItem
              value="__clear"
              onSelect={() => onChange([])}
              className="text-secondary"
            >
              {t.clearFilters}
            </CommandItem>
          </>
        ) : null}
      </CommandList>
    </Command>
  )
}

function DateRangeOptions({
  value,
  onChange,
}: {
  value?: string
  onChange: (value: string | null) => void
}) {
  const t = useMessages(dataViewMessages)
  const custom =
    value && !(DATE_PRESETS as readonly string[]).includes(value)
      ? value.split("..")
      : ["", ""]
  const [from, setFrom] = useState(custom[0] ?? "")
  const [to, setTo] = useState(custom[1] ?? "")

  return (
    <>
      {/* The form stays outside the list: Command takes the arrow and Enter keys. */}
      <Command>
        <CommandList>
          {DATE_PRESETS.map((preset) => (
            <CommandItem
              key={preset}
              value={preset}
              data-checked={value === preset}
              onSelect={() => onChange(value === preset ? null : preset)}
            >
              {t.date[preset]}
            </CommandItem>
          ))}
        </CommandList>
      </Command>
      <form
        className="flex flex-col gap-2 border-t p-3"
        onSubmit={(event) => {
          event.preventDefault()
          onChange(from || to ? `${from}..${to}` : null)
        }}
      >
        <p className="text-xm font-medium text-secondary">{t.date.custom}</p>
        <div className="flex flex-col gap-2">
          <div className="flex flex-col gap-1">
            <Label htmlFor="dv-date-from" className="text-xs text-secondary">
              {t.date.from}
            </Label>
            <DatePicker
              id="dv-date-from"
              size="sm"
              value={from}
              max={to || undefined}
              onValueChange={setFrom}
            />
          </div>
          <div className="flex flex-col gap-1">
            <Label htmlFor="dv-date-to" className="text-xs text-secondary">
              {t.date.to}
            </Label>
            <DatePicker
              id="dv-date-to"
              size="sm"
              value={to}
              min={from || undefined}
              onValueChange={setTo}
            />
          </div>
        </div>
        <Button type="submit" size="sm" disabled={!from && !to}>
          {t.date.apply}
        </Button>
      </form>
    </>
  )
}
