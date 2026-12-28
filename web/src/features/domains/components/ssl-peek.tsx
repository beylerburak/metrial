import { PrivateDns } from "./private-dns"
import { TailscaleStatus } from "./tailscale-status"
import {
  CloudIcon,
  CircleAlertIcon,
  EyeOffIcon,
  FlaskConicalIcon,
  RadarIcon,
  ShieldCheckIcon,
  Trash2Icon,
} from "lucide-react"

import { Callout } from "@/components/shared/callout"
import { useState, type FormEvent } from "react"

import { CopyButton } from "@/components/shared/copy-button"
import { ConfirmDeleteDialog } from "@/components/shared/confirm-delete-dialog"
import { ConfirmDialog } from "@/components/shared/confirm-dialog"
import { FormSection } from "@/components/shared/form-section"
import { InfoRow, InfoSection } from "@/components/shared/info-section"
import { Alert, AlertDescription } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"
import { Spinner } from "@/components/ui/spinner"
import { Switch } from "@/components/ui/switch"
import { Textarea } from "@/components/ui/textarea"
import { useIsAdmin } from "@/features/auth"
import { useDnsProviders } from "@/features/dns-providers"
import { useMessages } from "@/i18n"
import { readString } from "@/lib/form-data"
import { useFormatters } from "@/lib/use-formatters"

import { useDomainError } from "../hooks/use-domain-error"
import {
  useSetPrivate,
  useSslMutations,
  useUpdateDomain,
} from "../hooks/use-domain-mutations"
import { domainsMessages } from "../messages"
import type {
  AccessLogQuery,
  AcmeChallenge,
  Domain,
  IssueOptions,
  SslOptions,
} from "../types"
import { SslBadge } from "./badges"
import { DomainPeek } from "./domain-peek"
import { ProbeResultCallout } from "./probe-result"

type SslPeekProps = {
  domain: Domain
  open: boolean
  onOpenChange: (open: boolean) => void
}

/** Certificate of one domain: Let's Encrypt, upload, www and HTTPS toggles, removal. */
export function SslPeek({ domain, open, onOpenChange }: SslPeekProps) {
  const t = useMessages(domainsMessages)
  const s = t.ssl
  const ssl = useSslMutations(domain)
  const update = useUpdateDomain(domain)
  const privacy = useSetPrivate(domain)
  const [publishOpen, setPublishOpen] = useState(false)
  const domainError = useDomainError()
  const { formatDateTime } = useFormatters()
  const [removeOpen, setRemoveOpen] = useState(false)
  const isAdmin = useIsAdmin()
  const providers = useDnsProviders(isAdmin)
  const [provider, setProvider] = useState<string | null>(null)
  // The domain's own provider (by name) until the admin picks another one.
  const own = providers.data?.find((p) => p.name === domain.dns_provider)
  const selected = provider ?? (own ? String(own.id) : "0")
  const [method, setMethod] = useState<AcmeChallenge | null>(null)
  const [dnsProvider, setDnsProvider] = useState<string | null>(null)
  const chosenMethod = method ?? domain.acme_challenge
  const chosenProvider = dnsProvider ?? (own ? String(own.id) : "")
  const automaticProviders = (providers.data ?? []).filter(
    (p) => p.kind !== "manual"
  )
  const cert = domain.certificate
  const challenge =
    ssl.wildcard.data?.status === "pending"
      ? ssl.wildcard.data.records
      : domain.dns_challenge
  const mutations = [
    ssl.issue,
    ssl.probe,
    ssl.selfSigned,
    ssl.wildcard,
    ssl.verify,
    ssl.upload,
    ssl.configure,
    ssl.remove,
    update,
    privacy,
  ]
  const failed = mutations.find((m) => m.isError)

  function handleIssue() {
    // Only admins/staff choose the method; others use what the domain has stored.
    let options: IssueOptions | undefined
    if (isAdmin) {
      options =
        chosenMethod === "dns-01"
          ? { challenge: "dns-01", provider: Number(chosenProvider) }
          : method === "http-01"
            ? { challenge: "http-01" }
            : undefined
    }
    ssl.issue.mutate(options)
  }

  function handleUpload(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    const form = event.currentTarget
    const data = new FormData(form)
    ssl.upload.mutate(
      {
        private_key: readString(data, "private_key"),
        certificate: readString(data, "certificate"),
      },
      { onSuccess: () => form.reset() }
    )
  }

  function handleHosts(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    const raw = readString(new FormData(event.currentTarget), "hosts")
    const hosts = raw
      .split(/[\s,]+/)
      .map((h) => h.trim())
      .filter(Boolean)
    update.mutate({ hosts })
  }

  function toggle(options: SslOptions) {
    ssl.configure.mutate(options)
  }

  return (
    <DomainPeek
      open={open}
      onOpenChange={(next) => {
        onOpenChange(next)
        if (!next) {
          for (const m of mutations) {
            m.reset()
          }
        }
      }}
      icon={ShieldCheckIcon}
      title={domain.name}
      description={s.description}
    >
      {failed ? (
        <Alert variant="destructive">
          <CircleAlertIcon />
          <AlertDescription>
            {failed === ssl.issue ||
            failed === ssl.wildcard ||
            failed === ssl.selfSigned
              ? `${s.issueFailed}. ${domainError(failed.error)}`
              : domainError(failed.error)}
          </AlertDescription>
        </Alert>
      ) : null}

      {domain.behind_cloudflare ? (
        <Callout icon={CloudIcon} lead={s.cloudflareLead}>
          {s.cloudflareNote}
        </Callout>
      ) : null}

      <InfoSection
        title={s.current}
        actions={
          cert ? (
            <Button
              variant="outline"
              size="sm"
              onClick={() => setRemoveOpen(true)}
            >
              <Trash2Icon />
              {s.remove}
            </Button>
          ) : null
        }
      >
        {cert ? (
          <>
            {cert.source === "selfsigned" ? (
              <Callout
                icon={FlaskConicalIcon}
                variant="caution"
                lead={s.selfSignedLead}
                className="m-4"
              >
                {s.selfSignedNote}
              </Callout>
            ) : null}
            <InfoRow label={s.expiresAt}>
              <span className="flex flex-wrap items-center gap-2">
                <SslBadge
                  certificate={cert}
                  behindCloudflare={domain.behind_cloudflare}
                />
                {formatDateTime(cert.expires_at)}
              </span>
            </InfoRow>
            <InfoRow label={s.issuer}>
              {cert.issuer} · {s.source[cert.source]}
              {cert.wildcard ? ` · ${s.wildcard}` : ""}
            </InfoRow>
            <InfoRow label={s.names}>
              <span>{cert.names.join(", ")}</span>
            </InfoRow>
            {cert.last_renewal_error ? (
              <InfoRow label={s.lastError}>
                <span className="text-error">{cert.last_renewal_error}</span>
              </InfoRow>
            ) : null}
          </>
        ) : (
          <div className="px-4 py-4 text-sm text-secondary">
            {s.noCertificate}
          </div>
        )}
      </InfoSection>

      <FormSection title={s.letsEncrypt} description={s.letsEncryptHint}>
        {domain.tailnet_only ? (
          <Callout icon={EyeOffIcon} lead={t.privacy.certificateLead}>
            {t.privacy.certificateNote}
          </Callout>
        ) : null}
        {isAdmin ? (
          <>
            <Field>
              <FieldLabel htmlFor="ssl-challenge">{s.challenge}</FieldLabel>
              <Select
                value={chosenMethod}
                onValueChange={(v) => setMethod(v as AcmeChallenge)}
              >
                <SelectTrigger id="ssl-challenge" className="w-full">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem value="http-01">{s.challengeHttp}</SelectItem>
                  <SelectItem value="dns-01">{s.challengeDns}</SelectItem>
                </SelectContent>
              </Select>
              <FieldDescription>{s.challengeHint}</FieldDescription>
            </Field>
            {chosenMethod === "dns-01" ? (
              <Field>
                <FieldLabel htmlFor="ssl-challenge-provider">
                  {s.challengeProvider}
                </FieldLabel>
                <Select value={chosenProvider} onValueChange={setDnsProvider}>
                  <SelectTrigger id="ssl-challenge-provider" className="w-full">
                    <SelectValue placeholder={s.challengeNoProvider} />
                  </SelectTrigger>
                  <SelectContent>
                    {automaticProviders.map((p) => (
                      <SelectItem key={p.id} value={String(p.id)}>
                        {p.name}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
              </Field>
            ) : null}
          </>
        ) : domain.acme_challenge === "dns-01" ? (
          <p className="text-sm text-secondary">
            {s.challengeIs(domain.dns_provider)}
          </p>
        ) : null}
        <div className="flex flex-wrap gap-2">
          <Button
            disabled={
              ssl.issue.isPending ||
              (isAdmin && chosenMethod === "dns-01" && !chosenProvider)
            }
            onClick={handleIssue}
          >
            {ssl.issue.isPending ? <Spinner /> : <ShieldCheckIcon />}
            {cert?.source === "letsencrypt" ? s.reissue : s.issue}
          </Button>
          {domain.tailnet_only ? null : (
            <Button
              variant="outline"
              disabled={ssl.probe.isPending}
              onClick={() => ssl.probe.mutate()}
            >
              {ssl.probe.isPending ? <Spinner /> : <RadarIcon />}
              {s.probe}
            </Button>
          )}
        </div>
        {ssl.probe.data ? <ProbeResultCallout result={ssl.probe.data} /> : null}
      </FormSection>

      {!cert || cert.source === "selfsigned" ? (
        <FormSection title={s.selfSignedTitle} description={s.selfSignedHint}>
          <div>
            <Button
              variant="outline"
              disabled={ssl.selfSigned.isPending}
              onClick={() => ssl.selfSigned.mutate()}
            >
              {ssl.selfSigned.isPending ? <Spinner /> : <FlaskConicalIcon />}
              {cert ? s.selfSignedRenew : s.selfSignedIssue}
            </Button>
          </div>
        </FormSection>
      ) : null}

      <FormSection title={s.wildcardTitle} description={s.wildcardHint}>
        {isAdmin ? (
          <Field>
            <FieldLabel htmlFor="ssl-provider">{s.provider}</FieldLabel>
            <Select value={selected} onValueChange={setProvider}>
              <SelectTrigger id="ssl-provider" className="w-full">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="0">{s.providerManual}</SelectItem>
                {(providers.data ?? [])
                  .filter((p) => p.kind !== "manual")
                  .map((p) => (
                    <SelectItem key={p.id} value={String(p.id)}>
                      {p.name}
                    </SelectItem>
                  ))}
              </SelectContent>
            </Select>
            <FieldDescription>{s.providerHint}</FieldDescription>
          </Field>
        ) : domain.dns_provider ? (
          <p className="text-sm text-secondary">
            {s.providerIs(domain.dns_provider)}
          </p>
        ) : null}
        <div>
          <Button
            variant="outline"
            disabled={ssl.wildcard.isPending}
            onClick={() =>
              ssl.wildcard.mutate(isAdmin ? Number(selected) : undefined)
            }
          >
            {ssl.wildcard.isPending ? <Spinner /> : <ShieldCheckIcon />}
            {cert?.wildcard ? s.wildcardReissue : s.wildcardIssue}
          </Button>
        </div>
        {challenge.length > 0 ? (
          <div className="flex flex-col gap-3 rounded-md border p-3">
            <p className="text-sm">{s.txtIntro}</p>
            {challenge.map((r) => (
              <div
                key={`${r.name}-${r.value}`}
                className="grid grid-cols-[auto_1fr] items-start gap-x-3 gap-y-1 text-sm"
              >
                <span className="text-secondary">{s.txtName}</span>
                <span className="flex min-w-0 items-center gap-1">
                  <span className="min-w-0 break-all">{r.name}</span>
                  <CopyButton
                    value={r.name}
                    label={s.copy}
                    copiedLabel={s.copied}
                  />
                </span>
                <span className="text-secondary">{s.txtValue}</span>
                <span className="flex min-w-0 items-start gap-1">
                  <span className="min-w-0 font-mono text-xs leading-5 break-all">
                    {r.value}
                  </span>
                  <CopyButton
                    value={r.value}
                    label={s.copy}
                    copiedLabel={s.copied}
                  />
                </span>
              </div>
            ))}
            <div>
              <Button
                disabled={ssl.verify.isPending}
                onClick={() => ssl.verify.mutate()}
              >
                {ssl.verify.isPending ? <Spinner /> : null}
                {s.verify}
              </Button>
            </div>
          </div>
        ) : null}
      </FormSection>

      {domain.private ? null : (
        <FormSection
          title={t.privacy.title}
          description={t.privacy.description}
        >
          <ToggleRow
            id="domain-tailnet-only"
            label={t.privacy.toggle}
            hint={t.privacy.hint}
            checked={domain.tailnet_only}
            disabled={privacy.isPending}
            onChange={(v) => (v ? privacy.mutate(true) : setPublishOpen(true))}
          />
          <TailscaleStatus />
          {isAdmin && domain.tailnet_only ? (
            <PrivateDns domain={domain} />
          ) : null}
        </FormSection>
      )}

      <FormSection
        title={s.hostnames.title}
        description={s.hostnames.description}
      >
        <ToggleRow
          id="domain-serve-www"
          label={s.hostnames.www(domain.name)}
          hint={s.hostnames.wwwHint}
          checked={domain.www}
          disabled={update.isPending}
          onChange={(v) => update.mutate({ www: v })}
        />
        {domain.kind !== "redirect" ? (
          <form onSubmit={handleHosts} className="flex flex-col gap-3">
            <Field>
              <FieldLabel htmlFor="domain-extra-hosts">
                {s.hostnames.extra}
              </FieldLabel>
              <Textarea
                id="domain-extra-hosts"
                name="hosts"
                key={domain.hosts.join(",")}
                rows={3}
                className="font-mono text-xs"
                placeholder="katalog.example.com"
                defaultValue={domain.hosts.join("\n")}
                spellCheck={false}
                autoComplete="off"
              />
              <FieldDescription>{s.hostnames.extraHint}</FieldDescription>
            </Field>
            <div>
              <Button
                type="submit"
                variant="outline"
                disabled={update.isPending}
              >
                {update.isPending ? <Spinner /> : null}
                {s.hostnames.extraSave}
              </Button>
            </div>
          </form>
        ) : null}
      </FormSection>

      {domain.kind !== "redirect" ? (
        <FormSection
          title={s.accessLog.title}
          description={s.accessLog.description}
        >
          <Field>
            <FieldLabel htmlFor="domain-access-log">
              {s.accessLog.label}
            </FieldLabel>
            <Select
              value={domain.access_log_query}
              disabled={update.isPending}
              onValueChange={(v) =>
                update.mutate({ access_log_query: v as AccessLogQuery })
              }
            >
              <SelectTrigger id="domain-access-log" className="w-full">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="full">{s.accessLog.full}</SelectItem>
                <SelectItem value="strip">{s.accessLog.strip}</SelectItem>
                <SelectItem value="off">{s.accessLog.off}</SelectItem>
              </SelectContent>
            </Select>
            <FieldDescription>
              {domain.access_log_query === "off"
                ? s.accessLog.offHint
                : s.accessLog.hint}
            </FieldDescription>
          </Field>
        </FormSection>
      ) : null}

      <FormSection title={s.settings} description={s.settingsHint}>
        <ToggleRow
          id="ssl-force-https"
          label={s.forceHttps}
          checked={domain.force_https}
          disabled={ssl.configure.isPending}
          onChange={(v) => toggle({ force_https: v })}
        />
        <ToggleRow
          id="ssl-hsts"
          label={s.hsts}
          hint={s.hstsHint}
          checked={domain.hsts}
          disabled={ssl.configure.isPending}
          onChange={(v) => toggle({ hsts: v })}
        />
        <ToggleRow
          id="ssl-http3"
          label={s.http3}
          hint={domain.tailnet_only ? t.privacy.noHttp3 : undefined}
          checked={domain.http3}
          disabled={ssl.configure.isPending || domain.tailnet_only}
          onChange={(v) => toggle({ http3: v })}
        />
        {cert?.source === "letsencrypt" ? (
          <ToggleRow
            id="ssl-auto-renew"
            label={s.autoRenew}
            checked={cert.auto_renew}
            disabled={ssl.configure.isPending}
            onChange={(v) => toggle({ auto_renew: v })}
          />
        ) : null}
      </FormSection>

      <form onSubmit={handleUpload}>
        <FormSection title={s.upload} description={s.uploadHint}>
          <Field>
            <FieldLabel htmlFor="ssl-key">{s.privateKey}</FieldLabel>
            <Textarea
              id="ssl-key"
              name="private_key"
              rows={4}
              className="font-mono text-xs"
              placeholder="-----BEGIN PRIVATE KEY-----"
              spellCheck={false}
              required
            />
          </Field>
          <Field>
            <FieldLabel htmlFor="ssl-chain">{s.chain}</FieldLabel>
            <Textarea
              id="ssl-chain"
              name="certificate"
              rows={4}
              className="font-mono text-xs"
              placeholder="-----BEGIN CERTIFICATE-----"
              spellCheck={false}
              required
            />
          </Field>
          <div>
            <Button
              type="submit"
              variant="outline"
              disabled={ssl.upload.isPending}
            >
              {ssl.upload.isPending ? <Spinner /> : null}
              {s.uploadSubmit}
            </Button>
          </div>
        </FormSection>
      </form>

      <ConfirmDialog
        open={publishOpen}
        onOpenChange={(next) => {
          if (!next) privacy.reset()
          setPublishOpen(next)
        }}
        title={t.privacy.publishTitle}
        description={t.privacy.publishDescription(domain.name)}
        submitLabel={t.privacy.publishSubmit}
        destructive
        isPending={privacy.isPending}
        error={privacy.isError ? domainError(privacy.error) : null}
        onConfirm={() =>
          privacy.mutate(false, { onSuccess: () => setPublishOpen(false) })
        }
      />

      <ConfirmDeleteDialog
        open={removeOpen}
        onOpenChange={setRemoveOpen}
        title={s.removeDialog.title}
        description={s.removeDialog.description}
        consequences={s.removeDialog.consequences}
        confirmValue={domain.name}
        confirmLabel={s.removeDialog.confirm(domain.name)}
        submitLabel={s.remove}
        isPending={ssl.remove.isPending}
        error={ssl.remove.isError ? domainError(ssl.remove.error) : null}
        onConfirm={() =>
          ssl.remove.mutate(undefined, {
            onSuccess: () => setRemoveOpen(false),
          })
        }
      />
    </DomainPeek>
  )
}

function ToggleRow({
  id,
  label,
  hint,
  checked,
  disabled,
  onChange,
}: {
  id: string
  label: string
  hint?: string
  checked: boolean
  disabled: boolean
  onChange: (checked: boolean) => void
}) {
  return (
    <Field
      orientation="horizontal"
      className="items-center justify-between gap-6"
    >
      <div className="flex flex-col gap-1">
        <FieldLabel htmlFor={id}>{label}</FieldLabel>
        {hint ? <FieldDescription>{hint}</FieldDescription> : null}
      </div>
      <Switch
        id={id}
        checked={checked}
        disabled={disabled}
        onCheckedChange={onChange}
      />
    </Field>
  )
}
