import { GlobeIcon, RadarIcon, TriangleAlertIcon } from "lucide-react"
import { useState, type FormEvent } from "react"
import { toast } from "sonner"

import { Callout } from "@/components/shared/callout"
import { SectionCard } from "@/components/shared/section-card"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { useDetectIp, useSetPublicIp } from "../hooks/use-setup"
import { isPrivateAddress, type Level } from "../lib/checks"
import { setupMessages } from "../messages"
import type { AddressScope, PublicStep } from "../types"
import { CheckItem, CheckList } from "./check-list"

const SCOPE_VARIANT: Record<AddressScope, "success" | "secondary" | "info"> = {
  public: "success",
  private: "secondary",
  tailscale: "info",
  loopback: "secondary",
  link_local: "secondary",
}

const SCOPE_ORDER: Record<AddressScope, number> = {
  public: 0,
  tailscale: 1,
  private: 2,
  link_local: 3,
  loopback: 4,
}

const INTERFACES_SHOWN = 5

/** Public address: the live check, the two fields, the interface list and the opt-in detect. */
export function PublicAddressStep({ step }: { step: PublicStep }) {
  const t = useMessages(setupMessages)
  const p = t.public
  const errorMessage = useErrorMessage()
  const save = useSetPublicIp()
  const detect = useDetectIp()
  const [ipv4, setIpv4] = useState(step.ipv4 ?? "")
  const [ipv6, setIpv6] = useState(step.ipv6 ?? "")
  const [allInterfaces, setAllInterfaces] = useState(false)
  // Public and Tailscale addresses first; container bridges make long lists.
  const interfaces = [...step.interfaces].sort(
    (a, b) => SCOPE_ORDER[a.scope] - SCOPE_ORDER[b.scope]
  )
  const visible = allInterfaces
    ? interfaces
    : interfaces.slice(0, INTERFACES_SHOWN)

  const shown = [step.ipv4, step.ipv6].filter(Boolean).join(", ")
  const level: Level =
    step.state === "public"
      ? step.saved
        ? "ok"
        : "warn"
      : step.state === "private"
        ? "warn"
        : "fail"
  const detail =
    step.state === "public"
      ? step.saved
        ? p.ok(shown)
        : p.okDetected(shown)
      : step.state === "private"
        ? `${p.private(shown)} ${p.privateHint}`
        : `${p.unknown} ${p.unknownHint}`

  function submit(event: FormEvent) {
    event.preventDefault()
    save.mutate(
      { ipv4: ipv4.trim(), ipv6: ipv6.trim() },
      { onSuccess: () => toast.success(p.saved) }
    )
  }

  function runDetect() {
    detect.mutate(undefined, {
      onSuccess: (echo) => {
        if (echo.ipv4) setIpv4(echo.ipv4)
        if (echo.ipv6) setIpv6(echo.ipv6)
        toast.success(p.detect.found)
      },
    })
  }

  const natNote = isPrivateAddress(ipv4) || isPrivateAddress(ipv6)

  return (
    <>
      <CheckList title={t.panel.checks}>
        <CheckItem level={level} title={p.checkTitle} detail={detail} />
      </CheckList>

      <form onSubmit={submit} className="flex flex-col gap-4">
        <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
          <Field>
            <FieldLabel htmlFor="setup-ipv4">{p.ipv4}</FieldLabel>
            <Input
              id="setup-ipv4"
              value={ipv4}
              onChange={(e) => setIpv4(e.target.value)}
              placeholder={p.ipv4Placeholder}
              inputMode="decimal"
              autoComplete="off"
              className="tabular-nums"
            />
          </Field>
          <Field>
            <FieldLabel htmlFor="setup-ipv6">{p.ipv6}</FieldLabel>
            <Input
              id="setup-ipv6"
              value={ipv6}
              onChange={(e) => setIpv6(e.target.value)}
              placeholder={p.ipv6Placeholder}
              autoComplete="off"
              className="tabular-nums"
            />
          </Field>
        </div>
        <FieldDescription className="text-sm text-secondary">
          {p.fieldHint}
        </FieldDescription>
        {natNote ? (
          <Callout
            icon={TriangleAlertIcon}
            variant="caution"
            lead={p.private(isPrivateAddress(ipv4) ? ipv4.trim() : ipv6.trim())}
          >
            {p.natNote}
          </Callout>
        ) : null}
        {save.isError ? (
          <p className="text-sm text-error">{errorMessage(save.error)}</p>
        ) : null}
        <div>
          <Button type="submit" loading={save.isPending}>
            {t.save}
          </Button>
        </div>
      </form>

      <div className="flex flex-col gap-2">
        <Callout
          icon={RadarIcon}
          variant={step.only_private ? "caution" : "info"}
          lead={p.detect.lead}
          action={
            <Button
              variant="outline"
              size="sm"
              loading={detect.isPending}
              onClick={runDetect}
            >
              {p.detect.button}
            </Button>
          }
        >
          {p.detect.text}{" "}
          <span className="tabular-nums">
            {p.detect.endpoint(step.echo_url)}
          </span>
        </Callout>
        {detect.isError ? (
          <p className="text-sm text-error">
            {p.detect.none}: {errorMessage(detect.error)}
          </p>
        ) : null}
        {detect.data && detect.data.errors.length > 0 ? (
          <p className="text-[13px] leading-[18px] text-secondary">
            {detect.data.errors.join(" · ")}
          </p>
        ) : null}
      </div>

      <SectionCard
        title={p.interfaces}
        description={p.interfacesDescription}
        as="ul"
      >
        {interfaces.length === 0 ? (
          <li className="px-4 py-3 text-sm text-secondary">{p.noInterfaces}</li>
        ) : (
          visible.map((a) => (
            <li
              key={`${a.interface}-${a.address}`}
              className="flex items-center gap-3 px-4 py-2.5"
            >
              <GlobeIcon
                aria-hidden
                strokeWidth={1.5}
                className="size-[18px] shrink-0 text-secondary"
              />
              <span className="min-w-0 flex-1 truncate text-sm text-foreground tabular-nums">
                {a.address}
              </span>
              <span className="text-[13px] text-secondary tabular-nums">
                {a.interface}
              </span>
              <Badge size="sm" variant={SCOPE_VARIANT[a.scope]}>
                {p.scope[a.scope]}
              </Badge>
            </li>
          ))
        )}
        {interfaces.length > INTERFACES_SHOWN ? (
          <li className="px-4 py-2">
            <Button
              variant="link"
              size="sm"
              onClick={() => setAllInterfaces((v) => !v)}
            >
              {allInterfaces ? p.showFewer : p.showAll(interfaces.length)}
            </Button>
          </li>
        ) : null}
      </SectionCard>
    </>
  )
}
