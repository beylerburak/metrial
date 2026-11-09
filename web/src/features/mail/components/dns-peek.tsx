import { NetworkIcon, RefreshCwIcon, XIcon } from "lucide-react"

import { CopyButton } from "@/components/shared/copy-button"
import { IconTile } from "@/components/shared/icon-tile"
import { QueryBoundary } from "@/components/shared/query-boundary"
import { SectionCard } from "@/components/shared/section-card"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import {
  Sheet,
  SheetClose,
  SheetContent,
  SheetDescription,
  SheetTitle,
} from "@/components/ui/sheet"
import { Spinner } from "@/components/ui/spinner"
import { commonMessages, useMessages } from "@/i18n"

import { useMailDns } from "../hooks/use-mail"
import { mailMessages } from "../messages"
import type { MailDomain, MailRecordCheck } from "../types"
import { DnsBadge } from "./badges"

type DnsPeekProps = {
  domain: MailDomain
  open: boolean
  onOpenChange: (open: boolean) => void
}

/** Right-side panel: the records to publish for a mail domain, each checked live. */
export function MailDnsPeek({ domain, open, onOpenChange }: DnsPeekProps) {
  const t = useMessages(mailMessages).dns
  const common = useMessages(commonMessages)
  const dns = useMailDns(domain.domain_id, open)

  return (
    <Sheet open={open} onOpenChange={onOpenChange}>
      <SheetContent
        side="right"
        showCloseButton={false}
        className="gap-0 border-gray-alpha-150 bg-background p-0 shadow-lg data-[side=right]:w-full data-[side=right]:sm:max-w-[42rem]"
      >
        <div className="flex items-center gap-3 px-6 pt-6">
          <IconTile size="sm">
            <NetworkIcon />
          </IconTile>
          <div className="flex min-w-0 flex-col">
            <SheetTitle className="truncate text-lg leading-[1.625rem] font-medium tracking-[-0.045px]">
              {domain.name}
            </SheetTitle>
            <SheetDescription className="text-sm text-secondary">
              {t.description}
            </SheetDescription>
          </div>
          <SheetClose
            className="absolute top-5 right-5 rounded-xs opacity-70 outline-ring transition-opacity hover:opacity-100 kbd:focus-visible:ring-2 [&_svg]:size-[1.125rem]"
            aria-label={common.close}
          >
            <XIcon />
          </SheetClose>
        </div>
        <div className="flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto px-6 pt-8 pb-6">
          <QueryBoundary query={dns}>
            {(check) => (
              <SectionCard
                title={t.title}
                as="ul"
                actions={
                  <>
                    <DnsBadge status={check.status} />
                    <Button
                      variant="outline"
                      size="sm"
                      disabled={dns.isFetching}
                      onClick={() => void dns.refetch()}
                    >
                      {dns.isFetching ? <Spinner /> : <RefreshCwIcon />}
                      {dns.isFetching ? t.checking : t.recheck}
                    </Button>
                  </>
                }
              >
                {check.records.map((r) => (
                  <RecordRow
                    key={`${r.name}-${r.type}-${r.value}`}
                    record={r}
                  />
                ))}
              </SectionCard>
            )}
          </QueryBoundary>
        </div>
      </SheetContent>
    </Sheet>
  )
}

/** One record with its live verdict (also used by the server mail card). */
export function RecordRow({ record: r }: { record: MailRecordCheck }) {
  const t = useMessages(mailMessages).dns

  return (
    <li className="flex flex-col gap-3 px-4 py-3 text-sm">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <span className="flex items-center gap-2 font-medium text-foreground">
          <Badge variant="outline" size="sm">
            {r.type}
          </Badge>
          {t.purposes[r.purpose]}
        </span>
        <DnsBadge status={r.status} optional={r.optional} />
      </div>
      <Field label={t.columns.name} value={r.name} />
      {r.missing ? (
        <p className="text-sm text-secondary">{t.setHostname}</p>
      ) : (
        <Field label={t.columns.value} value={r.value} />
      )}
      {r.status !== "ok" && r.detail ? (
        <p className="text-xs text-secondary">
          <span className="font-medium text-foreground">{t.reason}: </span>
          {r.detail}
        </p>
      ) : null}
      {r.status !== "ok" && r.found.length > 0 ? (
        <p className="font-mono text-xs break-all text-secondary">
          {t.found(r.found.join(" | "))}
        </p>
      ) : null}
    </li>
  )
}

/** Label over a mono value in a tinted box with its copy button. */
function Field({ label, value }: { label: string; value: string }) {
  const t = useMessages(mailMessages).dns
  return (
    <div className="flex flex-col gap-1">
      <span className="text-xs text-secondary uppercase">{label}</span>
      <div className="flex min-w-0 items-start justify-between gap-2 rounded-[10px] bg-gray-alpha-50 py-1.5 pr-1.5 pl-3">
        <span className="min-w-0 py-1 font-mono text-xs leading-5 break-all text-foreground">
          {value}
        </span>
        <CopyButton
          value={value}
          label={t.copy}
          copiedLabel={t.copied}
          size="icon-xs"
        />
      </div>
    </div>
  )
}
