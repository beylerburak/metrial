import { CalendarIcon, InfoIcon } from "lucide-react"
import { useId, useState } from "react"
import { toast } from "sonner"

import { Callout } from "@/components/shared/callout"
import {
  DataView,
  PrimaryCell,
  type DataViewColumn,
} from "@/components/shared/data-view"
import { QueryBoundary } from "@/components/shared/query-boundary"
import { SectionCard } from "@/components/shared/section-card"
import { SegmentedControl } from "@/components/shared/segmented-control"
import { SettingsRow, SettingsRows } from "@/components/shared/settings-rows"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Checkbox } from "@/components/ui/checkbox"
import { Field, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { Switch } from "@/components/ui/switch"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { useSpamMutations, useSpamServer } from "../../hooks/use-spam"
import { spamMessages } from "../../spam-messages"
import type {
  SpamAction,
  SpamServer,
  SpamServerSettings,
  SpamWindow,
} from "../../spam-types"
import { FormDialog } from "../form-dialog"
import { useSpamNumber, useSpamSummary } from "./format"

/** Tools & Settings › Mail server: rspamd status, counters and the server's spam defaults. */
export function SpamServerSection() {
  const query = useSpamServer()
  return (
    <QueryBoundary query={query} skeleton="section">
      {(spam) => <Section spam={spam} />}
    </QueryBoundary>
  )
}

function Section({ spam }: { spam: SpamServer }) {
  const t = useMessages(spamMessages).server
  const summary = useSpamSummary()
  const num = useSpamNumber()
  const errorMessage = useErrorMessage()
  const { server } = useSpamMutations()
  const [dialog, setDialog] = useState(false)
  const s = spam.settings
  const st = spam.status

  const toggle = (changes: Partial<SpamServerSettings>, message: string) =>
    server.mutate(changes, {
      onSuccess: () => toast.success(message),
      onError: (e) => toast.error(errorMessage(e)),
    })

  const [label, variant] = !st.installed
    ? ([t.notInstalled, "default"] as const)
    : st.running
      ? ([t.running, "success"] as const)
      : ([t.notRunning, "destructive"] as const)
  const learned =
    st.learned_spam !== null && st.learned_ham !== null
      ? t.learned(num(st.learned_spam), num(st.learned_ham))
      : null

  return (
    <SectionCard
      as="div"
      variant="bare"
      title={t.title}
      description={t.description}
    >
      {!st.installed ? (
        <Callout icon={InfoIcon} lead={t.notInstalledLead}>
          {t.notInstalledHint}
        </Callout>
      ) : null}
      <SettingsRows>
        {st.installed ? (
          <SettingsRow
            title={t.status}
            description={
              <>
                {[st.version ? t.version(st.version) : null, learned]
                  .filter(Boolean)
                  .join(" · ")}
                {st.error ? (
                  <span className="block text-error">{st.error}</span>
                ) : null}
              </>
            }
            action={
              <Badge size="sm" variant={variant}>
                {label}
              </Badge>
            }
          />
        ) : null}
        <SettingsRow
          title={t.enabled}
          description={t.enabledHint}
          action={
            <Switch
              aria-label={t.enabled}
              checked={s.enabled}
              disabled={server.isPending}
              onCheckedChange={(enabled) =>
                toggle({ enabled }, enabled ? t.on : t.off)
              }
            />
          }
        />
        <SettingsRow
          title={t.thresholds}
          description={summary({
            // The thresholds themselves, also while the filter is off.
            enabled: true,
            action: s.action,
            junk_score: s.junk_score,
            reject_score: s.reject ? s.reject_score : null,
          })}
          action={
            <Button variant="outline" onClick={() => setDialog(true)}>
              {t.change}
            </Button>
          }
        />
        <SettingsRow
          title={t.greylist}
          description={st.redis ? t.greylistHint : t.greylistNoRedis}
          action={
            <Switch
              aria-label={t.greylist}
              checked={s.greylist}
              // Turning it off always works; on needs Redis.
              disabled={server.isPending || (!st.redis && !s.greylist)}
              onCheckedChange={(greylist) =>
                toggle({ greylist }, greylist ? t.greylistOn : t.greylistOff)
              }
            />
          }
        />
      </SettingsRows>
      {st.installed ? <Counters day={st.day} week={st.week} /> : null}
      {dialog ? (
        <ThresholdsDialog settings={s} onClose={() => setDialog(false)} />
      ) : null}
    </SectionCard>
  )
}

type CounterRow = { id: "day" | "week"; window: SpamWindow }

function Counters({ day, week }: { day: SpamWindow; week: SpamWindow }) {
  const t = useMessages(spamMessages).server
  const num = useSpamNumber()
  const cell = (pick: (w: SpamWindow) => number) => (r: CounterRow) => (
    <span className="text-sm whitespace-nowrap text-foreground tabular-nums">
      {num(pick(r.window))}
    </span>
  )
  const column = (
    id: string,
    header: string,
    pick: (w: SpamWindow) => number,
    hideBelow?: "sm" | "md" | "lg"
  ): DataViewColumn<CounterRow> => ({
    id,
    header,
    width: "max-content",
    align: "right",
    hideBelow,
    cell: cell(pick),
  })
  const columns: DataViewColumn<CounterRow>[] = [
    {
      id: "period",
      header: t.period,
      width: "minmax(10rem,2fr)",
      hideable: false,
      cell: (r) => (
        <PrimaryCell
          icon={CalendarIcon}
          title={r.id === "day" ? t.day : t.week}
        />
      ),
    },
    column("in-scanned", t.inScanned, (w) => w.inbound.scanned),
    column("in-junk", t.inJunk, (w) => w.inbound.junk, "sm"),
    column("in-reject", t.inReject, (w) => w.inbound.reject, "sm"),
    column("out-scanned", t.outScanned, (w) => w.outbound.scanned, "md"),
    column("out-reject", t.outReject, (w) => w.outbound.reject, "md"),
  ]
  return (
    <DataView
      id="mail-spam-counters"
      urlPrefix="spamc"
      rows={[
        { id: "day", window: day },
        { id: "week", window: week },
      ]}
      columns={columns}
      getRowId={(r) => r.id}
      toolbar={false}
      pageSize={0}
      empty={{ icon: <CalendarIcon />, title: t.stats, description: "" }}
    />
  )
}

function ThresholdsDialog({
  settings: s,
  onClose,
}: {
  settings: SpamServerSettings
  onClose: () => void
}) {
  const t = useMessages(spamMessages)
  const d = t.dialog
  const errorMessage = useErrorMessage()
  const { server } = useSpamMutations()
  const id = useId()
  const [action, setAction] = useState<SpamAction>(s.action)
  const [junk, setJunk] = useState(String(s.junk_score))
  const [reject, setReject] = useState(s.reject)
  const [rejectScore, setRejectScore] = useState(String(s.reject_score))
  const parse = (raw: string) => {
    const n = Number(raw.trim().replace(",", "."))
    return raw.trim() !== "" && Number.isFinite(n) && n >= 0.5 && n <= 999
      ? n
      : null
  }
  const junkValue = parse(junk)
  const rejectValue = parse(rejectScore)
  const invalid = junkValue === null || (reject && rejectValue === null)

  return (
    <FormDialog
      open
      onOpenChange={(next) => (next ? null : onClose())}
      title={t.server.dialogTitle}
      description={t.server.dialogDescription}
      submitLabel={d.submit}
      isPending={server.isPending}
      invalid={invalid}
      error={
        server.isError
          ? errorMessage(server.error)
          : invalid
            ? d.invalidScore
            : null
      }
      onSubmit={() =>
        server.mutate(
          {
            action,
            junk_score: junkValue ?? s.junk_score,
            reject,
            ...(reject ? { reject_score: rejectValue ?? s.reject_score } : {}),
          },
          {
            onSuccess: () => {
              toast.success(t.server.saved)
              onClose()
            },
          }
        )
      }
    >
      <Field>
        <FieldLabel id={`${id}-action`}>{d.action}</FieldLabel>
        <SegmentedControl
          aria-labelledby={`${id}-action`}
          fullWidth
          value={action}
          onValueChange={setAction}
          options={[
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
          aria-invalid={junkValue === null}
          autoComplete="off"
        />
      </Field>
      <Field orientation="horizontal">
        <Checkbox
          id={`${id}-reject`}
          checked={reject}
          onCheckedChange={(v) => setReject(v === true)}
        />
        <FieldLabel htmlFor={`${id}-reject`}>{t.server.rejectOn}</FieldLabel>
      </Field>
      {reject ? (
        <Field>
          <FieldLabel htmlFor={`${id}-reject-score`}>
            {d.rejectScore}
          </FieldLabel>
          <Input
            id={`${id}-reject-score`}
            inputMode="decimal"
            value={rejectScore}
            onChange={(e) => setRejectScore(e.target.value)}
            aria-invalid={rejectValue === null}
            autoComplete="off"
          />
        </Field>
      ) : null}
    </FormDialog>
  )
}
