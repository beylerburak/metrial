import { SearchIcon, XIcon } from "lucide-react"
import { useId, useRef, useState } from "react"

import { Button } from "@/components/ui/button"
import {
  InputGroup,
  InputGroupAddon,
  InputGroupInput,
} from "@/components/ui/input-group"
import { Popover, PopoverAnchor, PopoverContent } from "@/components/ui/popover"
import { useMessages } from "@/i18n"
import { cn } from "@/lib/utils"

import { logsMessages } from "../messages"
import { applySuggestion, suggestionsFor, typingToken } from "../lib/tokens"

/**
 * The search input. While a `site:`, `status:`, `kind:` or `method:` token is being typed a
 * small popover offers values (arrow keys and Enter, or a click); focus stays in the input.
 */
export function SearchBox({
  value,
  onChange,
  sites,
}: {
  value: string
  onChange: (value: string) => void
  /** Site names for `site:` suggestions. */
  sites: string[]
}) {
  const t = useMessages(logsMessages)
  const listId = useId()
  const input = useRef<HTMLInputElement>(null)
  const [focused, setFocused] = useState(false)
  const [active, setActive] = useState(0)
  const [dismissed, setDismissed] = useState(false)
  const token = typingToken(value)
  const options = token ? suggestionsFor(token, sites) : []
  const open = focused && !dismissed && options.length > 0

  // A changed text is a new question: show its suggestions again.
  function change(next: string) {
    setDismissed(false)
    setActive(0)
    onChange(next)
  }

  function pick(option: string) {
    if (!token) return
    change(applySuggestion(value, token, option))
    input.current?.focus()
  }

  return (
    <Popover open={open}>
      <PopoverAnchor asChild>
        <InputGroup className="h-9 min-w-64 flex-1 rounded-lg">
          <InputGroupAddon>
            <SearchIcon aria-hidden />
          </InputGroupAddon>
          <InputGroupInput
            ref={input}
            data-hotkey-search
            role="combobox"
            aria-label={t.searchLabel}
            aria-expanded={open}
            aria-controls={listId}
            aria-autocomplete="list"
            aria-activedescendant={open ? `${listId}-${active}` : undefined}
            placeholder={t.searchPlaceholder}
            value={value}
            maxLength={512}
            spellCheck={false}
            autoComplete="off"
            onChange={(e) => change(e.target.value)}
            onFocus={() => setFocused(true)}
            onBlur={() => setFocused(false)}
            onKeyDown={(e) => {
              if (!open) return
              if (e.key === "ArrowDown") {
                e.preventDefault()
                setActive((i) => (i + 1) % options.length)
              } else if (e.key === "ArrowUp") {
                e.preventDefault()
                setActive((i) => (i - 1 + options.length) % options.length)
              } else if (e.key === "Enter" || e.key === "Tab") {
                e.preventDefault()
                pick(options[active] ?? options[0])
              } else if (e.key === "Escape") {
                e.preventDefault()
                setDismissed(true)
              }
            }}
          />
          {value ? (
            <InputGroupAddon align="inline-end">
              <Button
                type="button"
                variant="ghost"
                size="icon-3xs"
                aria-label={t.clearSearch}
                onClick={() => {
                  change("")
                  input.current?.focus()
                }}
              >
                <XIcon aria-hidden />
              </Button>
            </InputGroupAddon>
          ) : null}
        </InputGroup>
      </PopoverAnchor>
      <PopoverContent
        align="start"
        className="w-(--radix-popover-trigger-width) min-w-56 gap-0 p-1"
        // Focus stays in the input; the list is only an aid.
        onOpenAutoFocus={(e) => e.preventDefault()}
        onCloseAutoFocus={(e) => e.preventDefault()}
        onInteractOutside={(e) => {
          if (e.target === input.current) e.preventDefault()
        }}
      >
        <ul
          id={listId}
          role="listbox"
          aria-label={t.suggestions}
          className="m-0 flex list-none flex-col p-0"
        >
          {options.map((option, i) => (
            <li
              key={option}
              id={`${listId}-${i}`}
              role="option"
              aria-selected={i === active}
              // mousedown keeps the focus in the input.
              onMouseDown={(e) => {
                e.preventDefault()
                pick(option)
              }}
              onMouseEnter={() => setActive(i)}
              className={cn(
                "cursor-pointer truncate rounded-lg px-2 py-1.5 text-sm",
                i === active && "bg-gray-alpha-100"
              )}
            >
              <span className="text-secondary">{token?.key}:</span>
              {option}
            </li>
          ))}
        </ul>
      </PopoverContent>
    </Popover>
  )
}
