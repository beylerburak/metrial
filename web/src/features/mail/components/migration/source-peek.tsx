import { ServerIcon } from "lucide-react"
import { useState } from "react"

import { SidePeekForm } from "@/components/shared/side-peek"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"
import { Switch } from "@/components/ui/switch"
import { useSources } from "@/features/import"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { useMailSourceMutations } from "../../hooks/use-migration"
import { migrationMessages } from "../../migration-messages"
import type {
  MailRelayTls,
  MailSource,
  MailSyncMethod,
  MailTls,
  NewMailSource,
} from "../../migration-types"

const TLS: MailTls[] = ["tls", "starttls", "none"]
const RELAY_TLS: MailRelayTls[] = ["encrypt", "may", "none"]
const NO_IMPORT = "none"

/** Create (no `source`) or edit a source mail server in the right side panel. */
export function SourcePeek({
  open,
  source,
  onClose,
}: {
  open: boolean
  source: MailSource | null
  onClose: () => void
}) {
  return open ? (
    <SourceForm key={source?.id ?? "new"} source={source} onClose={onClose} />
  ) : null
}

function SourceForm({
  source,
  onClose,
}: {
  source: MailSource | null
  onClose: () => void
}) {
  const t = useMessages(migrationMessages).sources
  const f = t.form
  const errorMessage = useErrorMessage()
  const { create, update } = useMailSourceMutations()
  const mutation = source ? update : create
  const importSources = useSources()

  const [name, setName] = useState(source?.name ?? "")
  const [host, setHost] = useState(source?.host ?? "")
  const [imapPort, setImapPort] = useState(String(source?.imap_port ?? 993))
  const [imapTls, setImapTls] = useState<MailTls>(source?.imap_tls ?? "tls")
  const [pop3Port, setPop3Port] = useState(String(source?.pop3_port ?? 995))
  const [pop3Tls, setPop3Tls] = useState<MailTls>(source?.pop3_tls ?? "tls")
  const [smtpPort, setSmtpPort] = useState(String(source?.smtp_port ?? 25))
  const [relayPort, setRelayPort] = useState(String(source?.relay_port ?? 25))
  const [relayTls, setRelayTls] = useState<MailRelayTls>(
    source?.relay_tls ?? "may"
  )
  const [relayUser, setRelayUser] = useState(source?.relay_user ?? "")
  const [relayPassword, setRelayPassword] = useState("")
  const [verifyCert, setVerifyCert] = useState(source?.verify_cert ?? false)
  const [sync, setSync] = useState<MailSyncMethod>(
    source?.sync_method ?? "imap"
  )
  const [masterUser, setMasterUser] = useState(source?.master_user ?? "")
  const [masterPassword, setMasterPassword] = useState("")
  const [stagingDir, setStagingDir] = useState(source?.staging_dir ?? "")
  const [importId, setImportId] = useState(
    source?.import_source_id ? String(source.import_source_id) : NO_IMPORT
  )

  const needsMaster =
    sync === "imap" &&
    (masterUser.trim() === "" ||
      (masterPassword === "" && !source?.has_master_password))
  const needsImport = sync === "import" && importId === NO_IMPORT
  const needsEncrypt =
    (relayUser.trim() !== "" || relayPassword !== "") && relayTls !== "encrypt"
  const hint = needsMaster
    ? f.needsMaster
    : needsImport
      ? f.needsImport
      : needsEncrypt
        ? f.needsEncrypt
        : null
  const ready = name.trim() !== "" && host.trim() !== "" && hint === null

  function close() {
    mutation.reset()
    onClose()
  }

  function submit(): Promise<unknown> {
    const num = (v: string) => Number(v) || undefined
    const body: NewMailSource = {
      name: name.trim(),
      host: host.trim(),
      imap_port: num(imapPort),
      imap_tls: imapTls,
      pop3_port: num(pop3Port),
      pop3_tls: pop3Tls,
      smtp_port: num(smtpPort),
      relay_port: num(relayPort),
      relay_tls: relayTls,
      relay_user: relayUser.trim(),
      verify_cert: verifyCert,
      sync_method: sync,
      master_user: sync === "imap" ? masterUser.trim() : "",
      ...(relayPassword ? { relay_password: relayPassword } : {}),
      ...(sync === "imap" && masterPassword
        ? { master_password: masterPassword }
        : {}),
      import_source: importId === NO_IMPORT ? 0 : Number(importId),
      staging_dir: sync === "staged" ? stagingDir.trim() : "",
    }
    if (source) return update.mutateAsync({ id: source.id, changes: body })
    if (!body.import_source) delete body.import_source
    return create.mutateAsync(body)
  }

  const tlsSelect = (
    id: string,
    label: string,
    value: MailTls,
    set: (v: MailTls) => void
  ) => (
    <Field>
      <FieldLabel htmlFor={id}>{label}</FieldLabel>
      <Select value={value} onValueChange={(v) => set(v as MailTls)}>
        <SelectTrigger id={id} className="w-full">
          <SelectValue />
        </SelectTrigger>
        <SelectContent>
          {TLS.map((v) => (
            <SelectItem key={v} value={v}>
              {t.tls[v]}
            </SelectItem>
          ))}
        </SelectContent>
      </Select>
    </Field>
  )
  const portInput = (
    id: string,
    label: string,
    value: string,
    set: (v: string) => void
  ) => (
    <Field>
      <FieldLabel htmlFor={id}>{label}</FieldLabel>
      <Input
        id={id}
        inputMode="numeric"
        value={value}
        className="tabular-nums"
        onChange={(e) => set(e.target.value.replace(/\D/g, ""))}
      />
    </Field>
  )

  return (
    <SidePeekForm
      open
      icon={ServerIcon}
      onOpenChange={(next) => !next && close()}
      title={source ? f.editTitle(source.name) : f.createTitle}
      description={f.description}
      submitLabel={source ? f.save : f.submit}
      isPending={mutation.isPending}
      submitDisabled={!ready}
      error={
        mutation.isError
          ? errorMessage(mutation.error, { 409: f.duplicate })
          : null
      }
      onSubmit={submit}
    >
      <p className="text-sm text-secondary">{f.description}</p>
      <Field>
        <FieldLabel htmlFor="src-name">{f.name}</FieldLabel>
        <Input
          id="src-name"
          value={name}
          maxLength={64}
          autoComplete="off"
          autoFocus
          placeholder="plesk"
          onChange={(e) => setName(e.target.value)}
        />
      </Field>
      <Field>
        <FieldLabel htmlFor="src-host">{f.host}</FieldLabel>
        <Input
          id="src-host"
          value={host}
          autoComplete="off"
          spellCheck={false}
          placeholder="192.0.2.10"
          onChange={(e) => setHost(e.target.value)}
        />
        <FieldDescription>{f.hostHint}</FieldDescription>
      </Field>

      <h3 className="mt-2 text-md font-medium">{f.advanced}</h3>
      <div className="grid grid-cols-2 gap-4">
        {portInput("src-imap", f.imapPort, imapPort, setImapPort)}
        {tlsSelect("src-imap-tls", f.imapTls, imapTls, setImapTls)}
        {portInput("src-pop3", f.pop3Port, pop3Port, setPop3Port)}
        {tlsSelect("src-pop3-tls", f.pop3Tls, pop3Tls, setPop3Tls)}
        {portInput("src-smtp", f.smtpPort, smtpPort, setSmtpPort)}
        <span />
        {portInput("src-relay", f.relayPort, relayPort, setRelayPort)}
        <Field>
          <FieldLabel htmlFor="src-relay-tls">{f.relayTls}</FieldLabel>
          <Select
            value={relayTls}
            onValueChange={(v) => setRelayTls(v as MailRelayTls)}
          >
            <SelectTrigger id="src-relay-tls" className="w-full">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {RELAY_TLS.map((v) => (
                <SelectItem key={v} value={v}>
                  {t.relayTls[v]}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </Field>
      </div>
      <div className="grid grid-cols-2 gap-4">
        <Field>
          <FieldLabel htmlFor="src-relay-user">{f.relayUser}</FieldLabel>
          <Input
            id="src-relay-user"
            value={relayUser}
            autoComplete="off"
            onChange={(e) => setRelayUser(e.target.value)}
          />
        </Field>
        <Field>
          <FieldLabel htmlFor="src-relay-pass">{f.relayPassword}</FieldLabel>
          <Input
            id="src-relay-pass"
            type="password"
            value={relayPassword}
            autoComplete="new-password"
            placeholder={source?.has_relay_password ? f.stored : undefined}
            onChange={(e) => setRelayPassword(e.target.value)}
          />
        </Field>
      </div>
      <FieldDescription>
        {f.relayUserHint}
        {source?.has_relay_password ? ` ${f.passwordKeep}` : ""}
      </FieldDescription>
      <div className="flex items-center justify-between gap-4">
        <div className="flex flex-col">
          <FieldLabel htmlFor="src-verify">{f.verifyCert}</FieldLabel>
          <FieldDescription>{f.verifyCertHint}</FieldDescription>
        </div>
        <Switch
          id="src-verify"
          checked={verifyCert}
          onCheckedChange={setVerifyCert}
        />
      </div>

      <Field>
        <FieldLabel htmlFor="src-sync">{f.syncMethod}</FieldLabel>
        <Select
          value={sync}
          onValueChange={(v) => setSync(v as MailSyncMethod)}
        >
          <SelectTrigger id="src-sync" className="w-full">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {(["imap", "import", "staged"] as const).map((v) => (
              <SelectItem key={v} value={v}>
                {t.syncMethods[v]}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      </Field>
      {sync === "imap" ? (
        <>
          <div className="grid grid-cols-2 gap-4">
            <Field>
              <FieldLabel htmlFor="src-master-user">{f.masterUser}</FieldLabel>
              <Input
                id="src-master-user"
                value={masterUser}
                autoComplete="off"
                onChange={(e) => setMasterUser(e.target.value)}
              />
            </Field>
            <Field>
              <FieldLabel htmlFor="src-master-pass">
                {f.masterPassword}
              </FieldLabel>
              <Input
                id="src-master-pass"
                type="password"
                value={masterPassword}
                autoComplete="new-password"
                placeholder={source?.has_master_password ? f.stored : undefined}
                onChange={(e) => setMasterPassword(e.target.value)}
              />
            </Field>
          </div>
          <FieldDescription>
            {f.masterUserHint}
            {source?.has_master_password ? ` ${f.passwordKeep}` : ""}
          </FieldDescription>
        </>
      ) : (
        <>
          {sync === "staged" ? (
            <Field>
              <FieldLabel htmlFor="src-staging">{f.stagingDir}</FieldLabel>
              <Input
                id="src-staging"
                value={stagingDir}
                autoComplete="off"
                spellCheck={false}
                placeholder="/var/lib/metrial/mail-staging/plesk/mailnames"
                onChange={(e) => setStagingDir(e.target.value)}
              />
              <FieldDescription>{f.stagingDirHint}</FieldDescription>
            </Field>
          ) : null}
          <Field>
            <FieldLabel htmlFor="src-import">{f.importSource}</FieldLabel>
            <Select value={importId} onValueChange={setImportId}>
              <SelectTrigger id="src-import" className="w-full">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value={NO_IMPORT}>{f.noImportSource}</SelectItem>
                {(importSources.data ?? []).map((s) => (
                  <SelectItem key={s.id} value={String(s.id)}>
                    {s.name}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
            <FieldDescription>
              {sync === "staged" ? f.stagingImportHint : f.importSourceHint}
            </FieldDescription>
          </Field>
        </>
      )}
      {hint ? <p className="text-[13px] text-error">{hint}</p> : null}
    </SidePeekForm>
  )
}
