import { CopyButton } from "@/components/shared/copy-button"
import { Button } from "@/components/ui/button"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import { useIsOperator } from "@/features/auth"
import { commonMessages, useMessages } from "@/i18n"

import { mailMessages } from "../messages"
import type { ClientSetup, MailDomain } from "../types"

/** IMAP/POP3/SMTP settings for mail clients, one server row per distinct mail host. */
export function ClientDialog({
  domains,
  open,
  onOpenChange,
}: {
  domains: MailDomain[]
  open: boolean
  onOpenChange: (open: boolean) => void
}) {
  const t = useMessages(mailMessages)
  const common = useMessages(commonMessages)
  const c = t.client
  const isOperator = useIsOperator()
  const hosts = new Map<string, { setup: ClientSetup; names: string[] }>()
  for (const d of domains) {
    if (!d.mail) continue
    // "" = no mail host name yet (shown as "set the mail host name first").
    const key = d.mail.client.host ?? ""
    const entry = hosts.get(key)
    if (entry) entry.names.push(d.name)
    else hosts.set(key, { setup: d.mail.client, names: [d.name] })
  }
  const hasWebmail = domains.some((d) => d.mail?.webmail)
  const first = [...hosts.values()][0]?.setup
  if (!first) return null

  const rows: { label: string; value: string }[] = [
    { label: c.imap, value: c.port(first.imap_port, c.ssl) },
    { label: c.pop3, value: c.port(first.pop3_port, c.ssl) },
    {
      label: c.smtp,
      value: `${c.port(first.smtps_port, c.ssl)} · ${c.port(first.submission_port, c.starttls)}`,
    },
    { label: c.username, value: c.usernameValue },
  ]

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>{c.title}</DialogTitle>
          <DialogDescription>{c.description}</DialogDescription>
        </DialogHeader>
        <dl className="divide-y divide-gray-alpha-150 rounded-xl border border-gray-alpha-150">
          {[...hosts.entries()].map(([host, { names }]) => (
            <div
              key={host || "-"}
              className="flex min-h-11 items-center gap-3 px-4 py-2 text-sm"
            >
              <dt className="w-32 shrink-0 text-secondary">
                {hosts.size > 1
                  ? `${c.server} (${names.join(", ")})`
                  : c.server}
              </dt>
              {host ? (
                <>
                  <dd className="min-w-0 flex-1 text-xm break-all tabular-nums">
                    {host}
                  </dd>
                  <CopyButton
                    value={host}
                    label={t.dns.copy}
                    copiedLabel={t.dns.copied}
                  />
                </>
              ) : (
                <dd className="min-w-0 flex-1 text-secondary">
                  {t.dns.setHostname}
                </dd>
              )}
            </div>
          ))}
          {rows.map((r) => (
            <div
              key={r.label}
              className="flex min-h-11 items-center gap-3 px-4 py-2 text-sm"
            >
              <dt className="w-32 shrink-0 text-secondary">{r.label}</dt>
              <dd className="min-w-0 flex-1">{r.value}</dd>
            </div>
          ))}
        </dl>
        {hasWebmail || isOperator ? (
          <p className="text-sm text-secondary">
            {hasWebmail ? c.webmailAvailable : c.webmail}
          </p>
        ) : null}
        <DialogFooter>
          <Button
            type="button"
            variant="outline"
            onClick={() => onOpenChange(false)}
          >
            {common.close}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
