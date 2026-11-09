import { ChevronDownIcon, ExternalLinkIcon } from "lucide-react"

import { Button } from "@/components/ui/button"
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"
import { useMessages } from "@/i18n"

import { useOpenWebmail } from "../hooks/use-webmail-sso"
import { mailMessages } from "../messages"
import type { MailDomain, Mailbox, WebmailAddress } from "../types"

/** The webmail address of a domain, `null` unless mail is on and the server has Roundcube. */
export function webmailOf(domain: MailDomain | undefined) {
  return domain?.mail?.enabled ? (domain.mail.webmail ?? null) : null
}

/** Opens a webmail address (the login page) in a new tab. */
export function openWebmail(webmail: WebmailAddress) {
  window.open(webmail.url, "_blank", "noopener,noreferrer")
}

/**
 * "Open webmail" outline button. It logs straight into Roundcube as a mailbox (single-use link
 * from the panel): one mailbox opens directly, several give a menu of mailboxes followed by the
 * domains' login pages. Without mailboxes it opens the login page. Renders nothing when no
 * domain has webmail.
 */
export function WebmailButton({
  domains,
  mailboxes,
}: {
  domains: MailDomain[]
  mailboxes: Mailbox[]
}) {
  const t = useMessages(mailMessages).domains.webmail
  const sso = useOpenWebmail()
  const withWebmail = domains.filter((d) => webmailOf(d))
  const first = withWebmail[0]
  const webmail = webmailOf(first)
  if (!first || !webmail) return null

  const webmailById = new Map(
    withWebmail.map((d) => [d.domain_id, webmailOf(d)] as const)
  )
  const usable = mailboxes.filter((m) => webmailById.get(m.domain_id))
  const icon = <ExternalLinkIcon strokeWidth={1.5} />

  if (usable.length === 1) {
    const m = usable[0]
    return (
      <Button
        variant="outline"
        size="sm"
        disabled={sso.isPending}
        aria-label={t.label(m.address)}
        onClick={() => sso.open(m, webmailById.get(m.domain_id) ?? null)}
      >
        {icon}
        {t.open}
      </Button>
    )
  }

  if (usable.length === 0 && withWebmail.length === 1) {
    return (
      <Button asChild variant="outline" size="sm">
        <a
          href={webmail.url}
          target="_blank"
          rel="noopener noreferrer"
          aria-label={t.label(first.name)}
        >
          {icon}
          {t.open}
        </a>
      </Button>
    )
  }

  return (
    <DropdownMenu modal={false}>
      <DropdownMenuTrigger asChild>
        <Button variant="outline" size="sm" disabled={sso.isPending}>
          {icon}
          {t.open}
          <ChevronDownIcon strokeWidth={1.5} />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="max-h-80 overflow-y-auto">
        {usable.length > 0 ? (
          <>
            <DropdownMenuLabel>{t.loginAs}</DropdownMenuLabel>
            {usable.map((m) => (
              <DropdownMenuItem
                key={m.id}
                onSelect={() =>
                  sso.open(m, webmailById.get(m.domain_id) ?? null)
                }
              >
                {m.address}
              </DropdownMenuItem>
            ))}
            <DropdownMenuSeparator />
          </>
        ) : null}
        {withWebmail.map((d) => (
          <DropdownMenuItem
            key={d.domain_id}
            onSelect={() => {
              const w = webmailOf(d)
              if (w) openWebmail(w)
            }}
          >
            {t.loginPage(d.name)}
          </DropdownMenuItem>
        ))}
      </DropdownMenuContent>
    </DropdownMenu>
  )
}
