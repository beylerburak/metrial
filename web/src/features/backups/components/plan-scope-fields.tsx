import { useState } from "react"

import { CheckboxOption } from "@/components/shared/checkbox-option"
import { SegmentedControl } from "@/components/shared/segmented-control"
import { Checkbox } from "@/components/ui/checkbox"
import { Field, FieldDescription, FieldTitle } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { Label } from "@/components/ui/label"
import { Switch } from "@/components/ui/switch"
import { useMessages } from "@/i18n"
import { projectName } from "@/lib/project-name"

import { useSubscriptionOptions } from "../hooks/use-backups"
import {
  CONTENT_KEYS,
  withEntry,
  type PlanDraft,
  type SetDraft,
} from "../lib/plan-draft"
import { backupsMessages } from "../messages"
import { planMessages } from "../plan-messages"
import type { PlanSelection } from "../plan-types"
import { PlanExceptionsField } from "./plan-exceptions-field"

const SELECTIONS: PlanSelection[] = ["all", "except", "only", "none"]

/** What a plan backs up: the panel, which subscriptions, their contents and exceptions. */
export function PlanScopeFields({
  draft,
  set,
}: {
  draft: PlanDraft
  set: SetDraft
}) {
  const t = useMessages(planMessages)
  const p = t.peek
  const labels = useMessages(backupsMessages).contentLabels
  const subscriptions = useSubscriptionOptions()
  const all = subscriptions.data ?? []
  const listing =
    draft.subscriptions === "except" || draft.subscriptions === "only"

  return (
    <>
      <Field orientation="horizontal" className="items-center justify-between">
        <div className="flex min-w-0 flex-col">
          <Label htmlFor="plan-panel">{p.includePanel}</Label>
          <FieldDescription>{p.includePanelHint}</FieldDescription>
        </div>
        <Switch
          id="plan-panel"
          checked={draft.include_panel}
          onCheckedChange={(v) => set("include_panel", v)}
        />
      </Field>

      <Field>
        <FieldTitle>{p.subscriptions}</FieldTitle>
        <SegmentedControl<PlanSelection>
          aria-label={p.subscriptions}
          fullWidth
          value={draft.subscriptions}
          onValueChange={(v) => set("subscriptions", v)}
          options={SELECTIONS.map((value) => ({
            value,
            label: p.selection[value],
          }))}
        />
        {draft.subscriptions === "none" ? (
          <FieldDescription
            className={draft.include_panel ? undefined : "text-error"}
          >
            {draft.include_panel ? p.noneHint : p.noneWithoutPanel}
          </FieldDescription>
        ) : draft.subscriptions !== "all" ? (
          <FieldDescription>
            {draft.subscriptions === "except" ? p.exceptHint : p.onlyHint}
          </FieldDescription>
        ) : null}
        {listing ? (
          <SubscriptionList
            options={all}
            listed={
              new Set(
                draft.selected
                  .filter((s) => s.listed)
                  .map((s) => s.subscription_id)
              )
            }
            onToggle={(id, listed) =>
              set(
                "selected",
                withEntry(draft.selected, id, (s) => ({ ...s, listed }))
              )
            }
          />
        ) : null}
      </Field>

      {draft.subscriptions !== "none" ? (
        <>
          <Field>
            <FieldTitle>{p.content}</FieldTitle>
            <div className="flex flex-wrap gap-x-5 gap-y-2">
              {CONTENT_KEYS.map((key) => (
                <div key={key} className="flex items-center gap-2">
                  <Checkbox
                    id={`plan-content-${key}`}
                    checked={draft.content[key]}
                    onCheckedChange={(v) =>
                      set("content", { ...draft.content, [key]: v === true })
                    }
                  />
                  <Label htmlFor={`plan-content-${key}`}>{labels[key]}</Label>
                </div>
              ))}
            </div>
            <FieldDescription>{p.contentHint}</FieldDescription>
          </Field>
          <PlanExceptionsField draft={draft} set={set} options={all} />
        </>
      ) : null}
    </>
  )
}

/** Filterable checkbox list of the subscriptions (the except/only list). */
function SubscriptionList({
  options,
  listed,
  onToggle,
}: {
  options: { id: number; name?: string | null; domain: string }[]
  listed: Set<number>
  onToggle: (id: number, listed: boolean) => void
}) {
  const p = useMessages(planMessages).peek
  const [filter, setFilter] = useState("")
  const needle = filter.trim().toLowerCase()
  const shown = needle
    ? options.filter((o) => projectName(o).toLowerCase().includes(needle))
    : options

  if (options.length === 0) {
    return <p className="text-sm text-secondary">{p.noSubscriptions}</p>
  }
  return (
    <div className="flex flex-col gap-2">
      <div className="flex items-center gap-3">
        {options.length > 8 ? (
          <Input
            type="search"
            aria-label={p.filter}
            placeholder={p.filter}
            className="flex-1"
            value={filter}
            onChange={(e) => setFilter(e.target.value)}
          />
        ) : null}
        <span className="text-sm text-secondary tabular-nums">
          {p.selectedCount(listed.size)}
        </span>
      </div>
      <div className="flex max-h-64 flex-col gap-4 overflow-y-auto rounded-xl border p-4">
        {shown.map((o) => (
          <CheckboxOption
            key={o.id}
            title={projectName(o)}
            checked={listed.has(o.id)}
            onCheckedChange={(v) => onToggle(o.id, v)}
          />
        ))}
      </div>
    </div>
  )
}
