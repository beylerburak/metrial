import { ExternalLinkIcon } from "lucide-react"
import type { ReactNode } from "react"
import { Link } from "react-router"

import { CopyButton } from "@/components/shared/copy-button"
import { PaneBar, PaneBody, PaneRow } from "@/components/shared/tool-panes"
import { Button } from "@/components/ui/button"
import { useRecordPath } from "@/features/subscriptions"
import { useLocale, useLocalizedPath, useMessages } from "@/i18n"

import { logsMessages } from "../messages"
import type { LogLine } from "../types"
import { StatusBadge } from "./status-badge"

/** A long value under its label: wraps instead of truncating (paths, user agents, messages). */
function Block({ label, children }: { label: ReactNode; children: ReactNode }) {
  return (
    <div className="stack gap-1 py-1">
      <span className="text-sm font-normal text-foreground">{label}</span>
      <p className="m-0 font-mono text-xs leading-5 break-all text-secondary">
        {children}
      </p>
    </div>
  )
}

/** The selected line: its parsed fields, the raw line and a link to the site's monitoring. */
export function LineDetail({ line }: { line: LogLine }) {
  const t = useMessages(logsMessages)
  const f = t.fields
  const locale = useLocale()
  const localize = useLocalizedPath()
  const recordPath = useRecordPath()
  const time = new Date(line.time).toLocaleString(locale, {
    dateStyle: "medium",
    timeStyle: "medium",
  })

  return (
    <>
      <PaneBar title={t.detail}>
        <Button variant="outline" size="sm" asChild>
          <Link
            to={`${localize(recordPath(line.subscription_id))}?tab=observability`}
          >
            <ExternalLinkIcon aria-hidden />
            {t.openSite}
          </Link>
        </Button>
      </PaneBar>
      <PaneBody className="px-3 py-2">
        <PaneRow label={f.time}>
          <time dateTime={line.time} className="tabular-nums">
            {time}
          </time>
        </PaneRow>
        <PaneRow label={f.site}>
          <span className="truncate">{line.site}</span>
        </PaneRow>
        <PaneRow label={f.kind}>{t.kinds[line.kind]}</PaneRow>
        {line.kind === "access" ? (
          <PaneRow label={f.status}>
            <StatusBadge line={line} />
          </PaneRow>
        ) : null}
        {line.level ? <PaneRow label={f.level}>{line.level}</PaneRow> : null}
        {line.method ? <PaneRow label={f.method}>{line.method}</PaneRow> : null}
        {line.ip ? (
          <PaneRow label={f.ip}>
            <span className="font-mono text-xs">{line.ip}</span>
          </PaneRow>
        ) : null}
        {line.bytes !== null ? (
          <PaneRow label={f.bytes}>
            <span className="tabular-nums">
              {line.bytes.toLocaleString(locale)} B
            </span>
          </PaneRow>
        ) : null}
        {line.path ? <Block label={f.path}>{line.path}</Block> : null}
        {line.message ? <Block label={f.message}>{line.message}</Block> : null}
        {line.ua ? <Block label={f.ua}>{line.ua}</Block> : null}
        <div className="stack gap-1 pt-3 pb-1">
          <div className="hstack min-h-7 items-center justify-between gap-2">
            <span className="text-sm font-normal text-foreground">{f.raw}</span>
            <CopyButton
              value={line.raw}
              label={t.copyRaw}
              copiedLabel={t.copied}
              size="icon-2xs"
            />
          </div>
          <pre className="m-0 max-h-72 overflow-auto rounded-lg bg-gray-alpha-100 p-3 font-mono text-xs leading-5 break-all whitespace-pre-wrap text-foreground">
            {line.raw}
          </pre>
        </div>
      </PaneBody>
    </>
  )
}
