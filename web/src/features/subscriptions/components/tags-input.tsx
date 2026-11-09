import { XIcon } from "lucide-react"
import { useState, type KeyboardEvent } from "react"

import { Badge } from "@/components/ui/badge"
import { useMessages } from "@/i18n"

import { MAX_TAGS, isValidTag, normalizeTag } from "../lib/tags"
import { subscriptionsMessages } from "../messages"

type TagsInputProps = {
  tags: string[]
  onChange: (tags: string[]) => void
  disabled?: boolean
  /** A rejected entry (invalid or too many), shown by the caller. */
  onReject: (message: string | null) => void
}

/** Chips with a text box: Enter or comma adds, Backspace on an empty box removes the last. */
export function TagsInput({
  tags,
  onChange,
  disabled,
  onReject,
}: TagsInputProps) {
  const { tags: t } = useMessages(subscriptionsMessages)
  const [draft, setDraft] = useState("")

  function commit(raw: string) {
    const tag = normalizeTag(raw)
    if (tag === "") {
      setDraft("")
      return
    }
    if (!isValidTag(tag)) {
      onReject(t.invalid(tag))
      return
    }
    if (!tags.includes(tag)) {
      if (tags.length >= MAX_TAGS) {
        onReject(t.tooMany)
        return
      }
      onChange([...tags, tag])
    }
    onReject(null)
    setDraft("")
  }

  function handleKeyDown(event: KeyboardEvent<HTMLInputElement>) {
    if (event.key === "Enter" || event.key === ",") {
      event.preventDefault()
      commit(draft)
    } else if (event.key === "Backspace" && draft === "" && tags.length > 0) {
      onChange(tags.slice(0, -1))
    }
  }

  return (
    <div className="flex min-h-9 flex-wrap items-center gap-1.5 rounded-[10px] border border-gray-alpha-200 px-2 py-1.5 focus-within-ring focus-within:border-foreground hover:border-gray-alpha-300">
      {tags.map((tag) => (
        <Badge key={tag} variant="secondary" size="sm" className="gap-1">
          {tag}
          <button
            type="button"
            aria-label={t.remove(tag)}
            disabled={disabled}
            className="rounded-full focus-ring"
            onClick={() => onChange(tags.filter((x) => x !== tag))}
          >
            <XIcon strokeWidth={1.5} className="size-3" />
          </button>
        </Badge>
      ))}
      <input
        value={draft}
        disabled={disabled}
        placeholder={tags.length === 0 ? t.placeholder : ""}
        aria-label={t.label}
        className="min-w-32 flex-1 bg-transparent text-sm outline-none placeholder:text-subtle"
        autoComplete="off"
        autoCapitalize="off"
        spellCheck={false}
        onChange={(event) => setDraft(event.target.value)}
        onKeyDown={handleKeyDown}
        onBlur={() => draft.trim() !== "" && commit(draft)}
      />
    </div>
  )
}
