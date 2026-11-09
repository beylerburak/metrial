import { MailXIcon } from "lucide-react"
import { useState, type FormEvent } from "react"
import { toast } from "sonner"

import { Callout } from "@/components/shared/callout"
import { Button } from "@/components/ui/button"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { useSetMailHost, useSmtpCheck } from "../hooks/use-setup"
import { dnsLevel, ptrLevel } from "../lib/checks"
import { setupMessages } from "../messages"
import type { MailStep, SmtpProbe } from "../types"
import { CheckItem, CheckList } from "./check-list"
import { DnsDetail } from "./dns-detail"

/**
 * Mail server name: the name field, then forward DNS, reverse DNS (with provider-agnostic
 * instructions), certificate coverage, the inbound ports note and the opt-in port 25 test.
 */
export function MailHostStep({ step }: { step: MailStep }) {
  const t = useMessages(setupMessages)
  const m = t.mail
  const errorMessage = useErrorMessage()
  /** The probe's failure in the user's language; the server's words for unknown codes. */
  const probeError = (p: SmtpProbe) => {
    const e = m.outboundError
    switch (p.error_code) {
      case "blocked":
      case "no_greeting":
      case "bad_greeting":
        return e[p.error_code]
      case "connect_failed":
        return e.connect_failed(p.error ?? "")
      default:
        return p.error ?? ""
    }
  }
  const save = useSetMailHost()
  const smtp = useSmtpCheck()
  const [name, setName] = useState(step.hostname ?? step.suggested ?? "")

  if (!step.installed) {
    return (
      <Callout icon={MailXIcon} lead={m.notInstalledLead}>
        {m.notInstalledText}
      </Callout>
    )
  }

  function submit(event: FormEvent) {
    event.preventDefault()
    save.mutate(name.trim(), { onSuccess: () => toast.success(m.saved) })
  }

  const ptr = step.ptr
  const ip = ptr.ip ?? ""
  const ptrNames = ptr.names.join(", ")
  const needsPtrHelp = ptr.state === "mismatch" || ptr.state === "missing"
  const probe = smtp.data

  return (
    <>
      <form onSubmit={submit} className="flex flex-col gap-4">
        <Field>
          <FieldLabel htmlFor="setup-mail-host">{m.name}</FieldLabel>
          <Input
            id="setup-mail-host"
            value={name}
            onChange={(e) => setName(e.target.value)}
            placeholder={m.namePlaceholder}
            autoComplete="off"
            spellCheck={false}
            required
          />
          <FieldDescription className="text-sm text-secondary">
            {m.nameHint}
          </FieldDescription>
        </Field>
        {save.isError ? (
          <p className="text-sm text-error">{errorMessage(save.error)}</p>
        ) : null}
        <div>
          <Button type="submit" loading={save.isPending}>
            {t.save}
          </Button>
        </div>
      </form>

      <CheckList title={m.checks}>
        <CheckItem
          level={step.dns.name ? dnsLevel[step.dns.state] : "warn"}
          title={m.forward}
          detail={
            step.dns.name ? (
              <DnsDetail check={step.dns} />
            ) : (
              m.ptrState.no_name()
            )
          }
        />
        <CheckItem
          level={ptrLevel[ptr.state]}
          title={m.ptr}
          detail={m.ptrState[ptr.state](ip, ptrNames)}
        >
          {needsPtrHelp && step.hostname ? (
            <p className="rounded-[10px] bg-gray-alpha-50 px-3 py-2 text-[13px] leading-[18px] text-secondary">
              {m.ptrHowTo(ip, step.hostname)}
            </p>
          ) : null}
        </CheckItem>
        <CheckItem
          level={step.certificate_covers ? "ok" : "warn"}
          title={m.cert}
          detail={step.certificate_covers ? m.certOk : m.certMissing}
        />
        {step.records.map((r) => (
          <CheckItem
            key={r.name}
            level={r.status === "ok" ? "ok" : "warn"}
            title={r.purpose === "spf" ? m.hostSpf : m.hostDkim}
            detail={
              r.status === "ok" ? m.hostRecordOk(r.name) : m.hostRecordMissing
            }
          >
            {r.status !== "ok" ? (
              <p className="rounded-[10px] bg-gray-alpha-50 px-3 py-2 font-mono text-xs leading-5 break-all text-secondary">
                {r.type} {r.name} &quot;{r.value}&quot;
              </p>
            ) : null}
          </CheckItem>
        ))}
        <CheckItem level="info" title={m.inbound} detail={m.inboundText} />
        <CheckItem
          level={probe ? (probe.reachable ? "ok" : "fail") : "info"}
          title={m.outbound}
          detail={
            probe
              ? probe.reachable
                ? m.outboundOk(probe.target)
                : m.outboundFail(probe.target, probeError(probe))
              : m.outboundText
          }
        >
          <div className="flex flex-wrap items-center gap-2">
            <Button
              variant="outline"
              size="sm"
              loading={smtp.isPending}
              onClick={() => smtp.mutate(undefined)}
            >
              {m.outboundButton}
            </Button>
            {probe?.banner ? (
              <code className="truncate font-mono text-xs text-secondary">
                {probe.banner.trim()}
              </code>
            ) : null}
          </div>
          {smtp.isError ? (
            <p className="text-sm text-error">{errorMessage(smtp.error)}</p>
          ) : null}
        </CheckItem>
      </CheckList>
    </>
  )
}
