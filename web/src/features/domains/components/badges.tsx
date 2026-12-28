import { CloudIcon, EyeOffIcon, LockIcon, LockOpenIcon } from "lucide-react"
import type { ReactNode } from "react"

import { Badge } from "@/components/ui/badge"
import { Spinner } from "@/components/ui/spinner"
import { useMessages } from "@/i18n"
import { useFormatters } from "@/lib/use-formatters"

import { useDomainDns } from "../hooks/use-domain-dns"
import { certificateState } from "../lib"
import { domainsMessages } from "../messages"
import type { Certificate, DnsStatus, DomainKind } from "../types"

export type Tone = "success" | "info" | "danger" | "neutral"

const TONES: Record<Tone, string> = {
  success:
    "bg-green-100 text-green-950 dark:bg-green-500/15 dark:text-green-900",
  info: "bg-blue-100 text-blue-600",
  danger: "bg-red-100 text-red-950 dark:bg-red-500/20 dark:text-red-900",
  neutral: "bg-gray-alpha-100 text-foreground",
}

export function ToneBadge({
  tone,
  children,
}: {
  tone: Tone
  children: ReactNode
}) {
  return <Badge className={TONES[tone]}>{children}</Badge>
}

export function DomainKindBadge({ kind }: { kind: DomainKind }) {
  const t = useMessages(domainsMessages)
  return (
    <Badge variant={kind === "main" ? "default" : "outline"}>
      {t.kinds[kind]}
    </Badge>
  )
}

/** A domain served only over Tailscale. */
export function PrivateBadge() {
  const t = useMessages(domainsMessages)
  return (
    <ToneBadge tone="neutral">
      <EyeOffIcon />
      {t.privacy.badge}
    </ToneBadge>
  )
}

const DNS_TONES: Record<DnsStatus, Tone> = {
  ok: "success",
  partial: "info",
  mismatch: "danger",
  missing: "danger",
  unconfigured: "neutral",
  cloudflare: "info",
}

export function DnsStatusBadge({ status }: { status: DnsStatus }) {
  const t = useMessages(domainsMessages)
  return <ToneBadge tone={DNS_TONES[status]}>{t.dns[status]}</ToneBadge>
}

/** Runs the live DNS check for one domain and shows its outcome. */
export function LiveDnsBadge({ domainId }: { domainId: number }) {
  const t = useMessages(domainsMessages)
  const dns = useDomainDns(domainId)
  if (!dns.data) {
    return (
      <ToneBadge tone="neutral">
        {dns.isPending ? <Spinner className="size-3" /> : null}
        {dns.isPending ? t.dns.checking : t.dns.unconfigured}
      </ToneBadge>
    )
  }
  return <DnsStatusBadge status={dns.data.status} />
}

export function SslBadge({
  certificate,
  behindCloudflare = false,
}: {
  certificate: Certificate | null
  behindCloudflare?: boolean
}) {
  const t = useMessages(domainsMessages)
  const { formatDate } = useFormatters()
  if (
    behindCloudflare &&
    (!certificate || certificate.source === "selfsigned")
  ) {
    return (
      <ToneBadge tone="info">
        <CloudIcon />
        {t.ssl.behindCloudflare}
      </ToneBadge>
    )
  }
  if (!certificate) {
    return (
      <ToneBadge tone="neutral">
        <LockOpenIcon />
        {t.ssl.none}
      </ToneBadge>
    )
  }
  if (certificate.source === "selfsigned") {
    return (
      <ToneBadge tone="info">
        <LockIcon />
        {t.ssl.selfSignedBadge}
      </ToneBadge>
    )
  }
  const state = certificateState(certificate)
  const tone: Tone =
    state === "expired" || state === "failed"
      ? "danger"
      : state === "soon"
        ? "info"
        : "success"
  return (
    <ToneBadge tone={tone}>
      <LockIcon />
      {state === "expired"
        ? t.ssl.expired
        : t.ssl.expires(formatDate(certificate.expires_at))}
    </ToneBadge>
  )
}
