import { CircleCheckIcon, InfoIcon, OctagonAlertIcon } from "lucide-react"
import { useEffect, useState, type FormEvent } from "react"
import { useLocation } from "react-router"

import { Callout } from "@/components/shared/callout"
import { CheckboxOption } from "@/components/shared/checkbox-option"
import { MetadataSection } from "@/components/shared/metadata-grid"
import { Button } from "@/components/ui/button"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"
import { useFormatters } from "@/lib/use-formatters"

import { useSetPanelHost } from "../hooks/use-setup"
import { dnsLevel } from "../lib/checks"
import { setupMessages } from "../messages"
import type { PanelHostResult, PanelStep } from "../types"
import { CheckItem, CheckList } from "./check-list"
import { DnsDetail } from "./dns-detail"

const REDIRECT_AFTER_MS = 4000

/** Where the browser goes after a move: the new origin, same page and locale. */
function targetUrl(result: PanelHostResult, pathname: string): string {
  return `${result.url.replace(/\/$/, "")}${pathname}`
}

function Moved({ result }: { result: PanelHostResult }) {
  const t = useMessages(setupMessages).panel
  const { pathname } = useLocation()
  const to = targetUrl(result, pathname)
  useEffect(() => {
    const timer = window.setTimeout(() => {
      window.location.assign(to)
    }, REDIRECT_AFTER_MS)
    return () => window.clearTimeout(timer)
  }, [to])
  return (
    <Callout
      icon={CircleCheckIcon}
      lead={t.movedLead(result.url)}
      action={
        <Button variant="outline" size="sm" asChild>
          <a href={to}>{t.go}</a>
        </Button>
      }
    >
      {t.movedText}
    </Callout>
  )
}

/** Panel address: current host and certificate, DNS check, move form (https, or http only). */
export function PanelAddressStep({ step }: { step: PanelStep }) {
  const t = useMessages(setupMessages)
  const p = t.panel
  const errorMessage = useErrorMessage()
  const { formatDate } = useFormatters()
  const move = useSetPanelHost()
  const [host, setHost] = useState(step.host ?? step.suggested ?? "")
  const [httpOnly, setHttpOnly] = useState(false)

  const expires = step.certificate
    ? formatDate(new Date(step.certificate.expires_at * 1000).toISOString())
    : null

  function submit(event: FormEvent) {
    event.preventDefault()
    move.mutate({ host: host.trim(), tls: !httpOnly })
  }

  if (move.data) return <Moved result={move.data} />

  return (
    <>
      <MetadataSection
        title={p.current}
        items={[
          { label: p.host, value: step.host ?? p.notSet },
          { label: p.url, value: step.public_url ?? p.notSet },
          { label: p.https, value: step.https ? p.httpsOn : p.httpsOff },
          {
            label: p.certificate,
            value: step.certificate
              ? step.certificate.names.join(", ")
              : p.none,
          },
          ...(step.certificate
            ? [
                { label: p.issuer, value: step.certificate.issuer },
                { label: p.expires, value: expires },
              ]
            : []),
        ]}
      />

      <CheckList title={p.checks}>
        {step.dns.name ? (
          <CheckItem
            level={dnsLevel[step.dns.state]}
            title={p.dnsTitle(step.dns.name)}
            detail={<DnsDetail check={step.dns} />}
          />
        ) : (
          <CheckItem level="fail" title={p.host} detail={p.noHost} />
        )}
        <CheckItem
          level={step.https && step.certificate ? "ok" : "warn"}
          title={p.httpsTitle}
          detail={step.https && expires ? p.httpsOk(expires) : p.httpsMissing}
        />
      </CheckList>

      {!step.managed ? <Callout icon={InfoIcon} lead={p.managedOff} /> : null}

      <form onSubmit={submit} className="flex flex-col gap-4">
        <Field>
          <FieldLabel htmlFor="setup-panel-host">{p.newHost}</FieldLabel>
          <Input
            id="setup-panel-host"
            value={host}
            onChange={(e) => setHost(e.target.value)}
            placeholder={p.newHostPlaceholder}
            autoComplete="off"
            spellCheck={false}
            required
          />
          <FieldDescription className="text-sm text-secondary">
            {p.newHostHint}
          </FieldDescription>
        </Field>
        <CheckboxOption
          checked={httpOnly}
          onCheckedChange={setHttpOnly}
          title={p.httpOnly}
          description={p.httpOnlyHint}
        />
        {move.isError ? (
          <Callout icon={OctagonAlertIcon} variant="warning" lead={p.failed}>
            {errorMessage(move.error)}
          </Callout>
        ) : null}
        <div className="flex flex-wrap items-center gap-3">
          <Button type="submit" loading={move.isPending}>
            {httpOnly ? p.submitHttp : p.submit}
          </Button>
          {move.isPending && !httpOnly ? (
            <span className="text-sm text-secondary">{p.moving}</span>
          ) : null}
        </div>
      </form>
    </>
  )
}
