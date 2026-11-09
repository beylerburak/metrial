import { GlobeIcon, MailWarningIcon } from "lucide-react"

import { Callout } from "@/components/shared/callout"
import { QueryBoundary } from "@/components/shared/query-boundary"
import { SectionCard } from "@/components/shared/section-card"
import { SettingsRow, SettingsRows } from "@/components/shared/settings-rows"
import { useMessages } from "@/i18n"

import { useNetwork, useSettings } from "../hooks/use-settings"
import { settingsMessages } from "../messages"
import type { NetworkSource, NetworkView, Setting } from "../types"
import { EditableSettingsRow } from "./setting-rows"

type SourceMessages = {
  fromSetting: string
  fromEnv: string
  detected: (iface: string) => string
}

function sourceLabel(
  t: SourceMessages,
  source: NetworkSource,
  iface?: string
): string {
  if (source === "setting") return t.fromSetting
  if (source === "env") return t.fromEnv
  if (source === "interface") return t.detected(iface ?? "")
  return ""
}

/** Interface the detected address sits on, for "detected on eth0". */
function ifaceOf(view: NetworkView, address: string | null): string {
  return view.interfaces.find((a) => a.address === address)?.interface ?? ""
}

/**
 * General › public IPv4/IPv6: one row with both addresses and where they come from, a
 * Callout when only private addresses are known, and the server's addresses with their scope.
 * The edit dialog starts with the detected public address when none is saved.
 */
export function PublicAddressRows({ settings }: { settings: Setting[] }) {
  const t = useMessages(settingsMessages)
  const query = useNetwork()
  const fields = ["public_ipv4", "public_ipv6"]
    .map((key) => settings.find((s) => s.key === key))
    .filter((s): s is Setting => Boolean(s))
  return (
    <QueryBoundary query={query} skeleton="section">
      {(view) => {
        const n = t.network
        const p = view.public
        const line = (ip: string | null, source: NetworkSource) =>
          ip ? `${ip} · ${sourceLabel(n, source, ifaceOf(view, ip))}` : null
        const value =
          [line(p.ipv4, p.ipv4_source), line(p.ipv6, p.ipv6_source)]
            .filter(Boolean)
            .join(" · ") || n.none
        const prefill: Record<string, string> = {}
        if (p.ipv4 && p.ipv4_source === "interface")
          prefill.public_ipv4 = p.ipv4
        if (p.ipv6 && p.ipv6_source === "interface")
          prefill.public_ipv6 = p.ipv6
        return (
          <>
            {view.only_private ? (
              <Callout
                icon={GlobeIcon}
                variant="caution"
                lead={n.onlyPrivateLead}
              >
                {n.onlyPrivate}
              </Callout>
            ) : null}
            <SettingsRows>
              <EditableSettingsRow
                title={n.publicIps}
                value={value}
                settings={fields}
                dialogDescription={n.publicDescription}
                prefill={prefill}
              />
              <SettingsRow
                title={n.addresses}
                description={
                  <ul className="flex flex-col gap-0.5">
                    {view.interfaces.map((a) => (
                      <li key={a.address}>
                        <span className="text-xm text-foreground tabular-nums">
                          {a.address}
                        </span>{" "}
                        · {a.interface} · {n.scopes[a.scope] ?? a.scope}
                      </li>
                    ))}
                  </ul>
                }
              />
            </SettingsRows>
          </>
        )
      }}
    </QueryBoundary>
  )
}

/** Mail server › mail host name: editable, with a warning when it is unusable or not here. */
export function MailHostnameCard() {
  const t = useMessages(settingsMessages)
  const settings = useSettings()
  const network = useNetwork()
  const n = t.network
  return (
    <SectionCard
      as="div"
      variant="bare"
      title={n.mailTitle}
      description={n.mailDescription}
    >
      <QueryBoundary query={network} skeleton="section">
        {(view) => {
          const m = view.mail_hostname
          const setting = settings.data?.settings.find(
            (s) => s.key === "mail_hostname"
          )
          const warning = !m.value
            ? {
                lead: n.mailUnsetLead,
                text: m.rejected ? n.mailRejected(m.rejected) : n.mailUnset,
              }
            : m.resolves_to.length === 0
              ? { lead: n.mailNoResolveLead, text: n.mailNoResolve(m.value) }
              : !m.points_here
                ? {
                    lead: n.mailElsewhereLead,
                    text: n.mailElsewhere(m.value, m.resolves_to.join(", ")),
                  }
                : null
          const value = m.value
            ? [
                m.value,
                sourceLabel(n, m.source),
                m.resolves_to.length > 0
                  ? n.resolvesTo(m.resolves_to.join(", "))
                  : "",
              ]
                .filter(Boolean)
                .join(" · ")
            : (m.rejected ?? t.rows.notSet)
          return (
            <>
              {warning ? (
                <Callout
                  icon={MailWarningIcon}
                  variant={m.value ? "caution" : "warning"}
                  lead={warning.lead}
                >
                  {warning.text}
                </Callout>
              ) : null}
              <SettingsRows>
                {setting ? (
                  <EditableSettingsRow
                    title={t.fields.mail_hostname.label}
                    value={value}
                    settings={[setting]}
                    dialogDescription={t.fields.mail_hostname.description}
                  />
                ) : (
                  <SettingsRow
                    title={t.fields.mail_hostname.label}
                    description={value}
                  />
                )}
              </SettingsRows>
            </>
          )
        }}
      </QueryBoundary>
    </SectionCard>
  )
}
