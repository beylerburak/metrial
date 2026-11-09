import type { ReactNode } from "react"

import { Badge } from "@/components/ui/badge"
import { useMessages } from "@/i18n"

import { mailMessages } from "../messages"
import type { MailDnsStatus, MailDomain, MailRecordStatus } from "../types"

type Tone = "success" | "info" | "danger" | "neutral"

const VARIANTS = {
  success: "success",
  info: "info",
  danger: "destructive",
  neutral: "secondary",
} as const

export function ToneBadge({
  tone,
  size = "md",
  children,
}: {
  tone: Tone
  size?: "sm" | "md"
  children: ReactNode
}) {
  return (
    <Badge variant={VARIANTS[tone]} size={size}>
      {children}
    </Badge>
  )
}

export function MailStatusBadge({ domain }: { domain: MailDomain }) {
  const t = useMessages(mailMessages).domains.status
  if (!domain.supported)
    return (
      <ToneBadge tone="neutral" size="sm">
        {t.unsupported}
      </ToneBadge>
    )
  if (!domain.mail)
    return (
      <ToneBadge tone="neutral" size="sm">
        {t.none}
      </ToneBadge>
    )
  return domain.mail.enabled ? (
    <ToneBadge tone="success" size="sm">
      {t.on}
    </ToneBadge>
  ) : (
    <ToneBadge tone="info" size="sm">
      {t.off}
    </ToneBadge>
  )
}

const DNS_TONES: Record<MailRecordStatus | MailDnsStatus, Tone> = {
  ok: "success",
  partial: "info",
  mismatch: "danger",
  missing: "danger",
  error: "neutral",
  pending: "info",
}

export function DnsBadge({
  status,
  optional = false,
}: {
  status: MailRecordStatus | MailDnsStatus
  optional?: boolean
}) {
  const t = useMessages(mailMessages).dns
  const tone = optional && status !== "ok" ? "neutral" : DNS_TONES[status]
  return (
    <ToneBadge tone={tone} size="sm">
      {t.status[status]}
    </ToneBadge>
  )
}
