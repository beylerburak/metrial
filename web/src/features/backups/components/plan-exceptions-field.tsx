import { PlusIcon, Trash2Icon } from "lucide-react"
import { useState } from "react"

import { Button } from "@/components/ui/button"
import { Checkbox } from "@/components/ui/checkbox"
import { Field, FieldDescription, FieldTitle } from "@/components/ui/field"
import { Label } from "@/components/ui/label"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"
import { useMessages } from "@/i18n"

import {
  CONTENT_KEYS,
  FULL,
  isFull,
  withEntry,
  type PlanDraft,
  type SetDraft,
} from "../lib/plan-draft"
import { backupsMessages } from "../messages"
import { planMessages } from "../plan-messages"

/**
 * Per-subscription content overrides ("no mail for X"), stored in the plan's `selected` entries
 * next to the except/only marks. An exception left at full content is dropped on save.
 */
export function PlanExceptionsField({
  draft,
  set,
  options,
}: {
  draft: PlanDraft
  set: SetDraft
  options: { id: number; domain: string }[]
}) {
  const p = useMessages(planMessages).peek
  const labels = useMessages(backupsMessages).contentLabels
  const [ids, setIds] = useState<number[]>(() =>
    draft.selected
      .filter((s) => !isFull(s.content))
      .map((s) => s.subscription_id)
  )
  const domain = (id: number) =>
    options.find((o) => o.id === id)?.domain ?? `#${id}`
  const available = options.filter((o) => !ids.includes(o.id))
  const contentOf = (id: number) =>
    draft.selected.find((s) => s.subscription_id === id)?.content ?? FULL

  const add = (id: number) => {
    setIds((list) => [...list, id])
    set(
      "selected",
      withEntry(draft.selected, id, (s) => s)
    )
  }
  const remove = (id: number) => {
    setIds((list) => list.filter((x) => x !== id))
    set(
      "selected",
      withEntry(draft.selected, id, (s) => ({ ...s, content: { ...FULL } }))
    )
  }

  return (
    <Field>
      <FieldTitle>{p.exceptions}</FieldTitle>
      <FieldDescription>{p.exceptionsHint}</FieldDescription>
      {ids.length > 0 ? (
        <ul className="flex flex-col divide-y rounded-xl border">
          {ids.map((id) => (
            <li
              key={id}
              className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2 py-2 pr-2 pl-4"
            >
              <span className="min-w-0 truncate text-sm font-medium">
                {domain(id)}
              </span>
              <div className="flex items-center gap-4">
                {CONTENT_KEYS.map((key) => {
                  const inputId = `plan-exception-${id}-${key}`
                  return (
                    <div key={key} className="flex items-center gap-2">
                      <Checkbox
                        id={inputId}
                        size="sm"
                        // The plan's own content narrows every subscription.
                        disabled={!draft.content[key]}
                        checked={draft.content[key] && contentOf(id)[key]}
                        onCheckedChange={(v) =>
                          set(
                            "selected",
                            withEntry(draft.selected, id, (s) => ({
                              ...s,
                              content: { ...s.content, [key]: v === true },
                            }))
                          )
                        }
                      />
                      <Label htmlFor={inputId}>{labels[key]}</Label>
                    </div>
                  )
                })}
                <Button
                  type="button"
                  variant="ghost"
                  size="icon-sm"
                  aria-label={p.removeException(domain(id))}
                  onClick={() => remove(id)}
                >
                  <Trash2Icon />
                </Button>
              </div>
            </li>
          ))}
        </ul>
      ) : null}
      {available.length > 0 ? (
        <Select value="" onValueChange={(v) => add(Number(v))}>
          <SelectTrigger aria-label={p.addException} className="w-64">
            <span className="flex items-center gap-2 text-secondary">
              <PlusIcon className="size-4" strokeWidth={1.5} />
              <SelectValue placeholder={p.addException} />
            </span>
          </SelectTrigger>
          <SelectContent>
            {available.map((o) => (
              <SelectItem key={o.id} value={String(o.id)}>
                {o.domain}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      ) : null}
    </Field>
  )
}
