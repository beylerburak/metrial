import { useId, useState } from "react"
import { toast } from "sonner"

import { SegmentedControl } from "@/components/shared/segmented-control"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { Textarea } from "@/components/ui/textarea"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { useSpamMutations } from "../../hooks/use-spam"
import { spamMessages } from "../../spam-messages"
import type {
  SpamOverride,
  SpamOverrideChanges,
  SpamServerSettings,
} from "../../spam-types"
import { FormDialog } from "../form-dialog"
import { useSpamNumber } from "./format"

const MIN_SCORE = 0.5
const MAX_SCORE = 999

type Tri = "inherit" | "on" | "off"
type ActionChoice = "inherit" | "junk" | "header"

export type SpamTarget =
  | { kind: "domain"; id: number; name: string }
  | { kind: "mailbox"; id: number; name: string }

type SpamDialogProps = {
  target: SpamTarget
  override: SpamOverride
  /** What this level inherits field by field (server, or server + domain for a mailbox). */
  parent: SpamServerSettings
  /** Whether the server's filter is on (off wins over every override). */
  serverEnabled: boolean
  /** Mailbox: the domain's allow/deny counts, which add to its own. */
  parentLists?: { allow: number; deny: number }
  open: boolean
  onOpenChange: (open: boolean) => void
}

const tri = (v: boolean | null): Tri =>
  v === null ? "inherit" : v ? "on" : "off"
const fromTri = (v: Tri): boolean | null =>
  v === "inherit" ? null : v === "on"

/** Empty → `null` (inherit); a comma is accepted as the decimal mark. */
function parseScore(raw: string): number | null | undefined {
  const s = raw.trim().replace(",", ".")
  if (s === "") return null
  const n = Number(s)
  return Number.isFinite(n) && n >= MIN_SCORE && n <= MAX_SCORE ? n : undefined
}

const lines = (raw: string) =>
  raw
    .split(/[\n,]/)
    .map((l) => l.trim())
    .filter(Boolean)

/** Modal editor of a domain's or mailbox's spam settings; every field can inherit. */
export function SpamDialog({
  target,
  override: o,
  parent,
  serverEnabled,
  parentLists,
  open,
  onOpenChange,
}: SpamDialogProps) {
  const t = useMessages(spamMessages)
  const d = t.dialog
  const num = useSpamNumber()
  const errorMessage = useErrorMessage()
  const mutations = useSpamMutations()
  const mutation =
    target.kind === "domain" ? mutations.domain : mutations.mailbox
  const id = useId()

  const [enabled, setEnabled] = useState<Tri>(tri(o.enabled))
  const [action, setAction] = useState<ActionChoice>(o.action ?? "inherit")
  const [junk, setJunk] = useState(
    o.junk_score === null ? "" : String(o.junk_score)
  )
  const [reject, setReject] = useState<Tri>(tri(o.reject))
  const [rejectScore, setRejectScore] = useState(
    o.reject_score === null ? "" : String(o.reject_score)
  )
  const [allow, setAllow] = useState(o.allow.join("\n"))
  const [deny, setDeny] = useState(o.deny.join("\n"))

  const junkValue = parseScore(junk)
  const rejectValue = parseScore(rejectScore)
  const rejects = reject === "inherit" ? parent.reject : reject === "on"
  const filterOn = enabled === "inherit" ? parent.enabled : enabled === "on"
  const invalid =
    junkValue === undefined || (rejects && rejectValue === undefined)

  function close(next: boolean) {
    onOpenChange(next)
    if (!next) mutation.reset()
  }

  function submit() {
    const changes: SpamOverrideChanges = {
      enabled: fromTri(enabled),
      action: action === "inherit" ? null : action,
      junk_score: junkValue ?? null,
      reject: fromTri(reject),
      // A score kept while rejecting is off would come back the next time it is turned on.
      reject_score: rejects ? (rejectValue ?? null) : (o.reject_score ?? null),
      allow: lines(allow),
      deny: lines(deny),
    }
    mutation.mutate(
      { id: target.id, changes },
      {
        onSuccess: () => {
          toast.success(t.saved)
          close(false)
        },
      }
    )
  }

  const onOff = (v: boolean) => (v ? d.on : d.off)
  const actionLabel = (a: SpamServerSettings["action"]) =>
    a === "junk" ? d.junk : d.header

  return (
    <FormDialog
      open={open}
      onOpenChange={close}
      title={
        target.kind === "domain"
          ? d.titleDomain(target.name)
          : d.titleMailbox(target.name)
      }
      description={d.description}
      submitLabel={d.submit}
      isPending={mutation.isPending}
      invalid={invalid}
      error={
        mutation.isError
          ? errorMessage(mutation.error)
          : invalid
            ? d.invalidScore
            : null
      }
      onSubmit={submit}
    >
      <Field>
        <FieldLabel id={`${id}-enabled`}>{d.filter}</FieldLabel>
        <SegmentedControl
          aria-labelledby={`${id}-enabled`}
          fullWidth
          value={enabled}
          onValueChange={setEnabled}
          options={[
            { value: "inherit", label: d.inherit(onOff(parent.enabled)) },
            { value: "on", label: d.on },
            { value: "off", label: d.off },
          ]}
        />
        {!serverEnabled ? (
          <FieldDescription>{d.serverOff}</FieldDescription>
        ) : null}
      </Field>
      {filterOn ? (
        <>
          <Field>
            <FieldLabel id={`${id}-action`}>{d.action}</FieldLabel>
            <SegmentedControl
              aria-labelledby={`${id}-action`}
              fullWidth
              value={action}
              onValueChange={setAction}
              options={[
                {
                  value: "inherit",
                  label: d.inherit(actionLabel(parent.action)),
                },
                { value: "junk", label: d.junk },
                { value: "header", label: d.header },
              ]}
            />
          </Field>
          <Field>
            <FieldLabel htmlFor={`${id}-junk`}>{d.junkScore}</FieldLabel>
            <Input
              id={`${id}-junk`}
              inputMode="decimal"
              value={junk}
              onChange={(e) => setJunk(e.target.value)}
              placeholder={num(parent.junk_score)}
              aria-invalid={junkValue === undefined}
              autoComplete="off"
            />
            <FieldDescription>
              {d.scoreHint(num(parent.junk_score))}
            </FieldDescription>
          </Field>
          <Field>
            <FieldLabel id={`${id}-reject`}>{d.reject}</FieldLabel>
            <SegmentedControl
              aria-labelledby={`${id}-reject`}
              fullWidth
              value={reject}
              onValueChange={setReject}
              options={[
                {
                  value: "inherit",
                  label: d.inherit(
                    parent.reject ? num(parent.reject_score) : d.off
                  ),
                },
                { value: "on", label: d.on },
                { value: "off", label: d.off },
              ]}
            />
          </Field>
          {rejects ? (
            <Field>
              <FieldLabel htmlFor={`${id}-reject-score`}>
                {d.rejectScore}
              </FieldLabel>
              <Input
                id={`${id}-reject-score`}
                inputMode="decimal"
                value={rejectScore}
                onChange={(e) => setRejectScore(e.target.value)}
                placeholder={num(parent.reject_score)}
                aria-invalid={rejectValue === undefined}
                autoComplete="off"
              />
              <FieldDescription>
                {d.rejectScoreHint(num(parent.reject_score))}
              </FieldDescription>
            </Field>
          ) : null}
        </>
      ) : null}
      <ListField
        id={`${id}-allow`}
        label={d.allow}
        value={allow}
        onChange={setAllow}
        extra={parentLists?.allow}
      />
      <ListField
        id={`${id}-deny`}
        label={d.deny}
        value={deny}
        onChange={setDeny}
        extra={parentLists?.deny}
      />
    </FormDialog>
  )
}

function ListField({
  id,
  label,
  value,
  onChange,
  extra,
}: {
  id: string
  label: string
  value: string
  onChange: (value: string) => void
  /** Entries inherited from the domain. */
  extra?: number
}) {
  const d = useMessages(spamMessages).dialog
  return (
    <Field>
      <FieldLabel htmlFor={id}>{label}</FieldLabel>
      <Textarea
        id={id}
        rows={3}
        value={value}
        onChange={(e) => onChange(e.target.value)}
        placeholder={"friend@example.com\nexample.org"}
        spellCheck={false}
        autoCapitalize="off"
      />
      <FieldDescription>
        {d.listHint}
        {extra ? ` ${d.listPlus(extra)}` : null}
      </FieldDescription>
    </Field>
  )
}
