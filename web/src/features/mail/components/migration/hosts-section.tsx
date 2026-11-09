import {
  CloudIcon,
  DownloadIcon,
  GlobeLockIcon,
  PlusIcon,
  ShieldCheckIcon,
  Trash2Icon,
  UploadIcon,
} from "lucide-react"
import { useState } from "react"

import { ConfirmDialog } from "@/components/shared/confirm-dialog"
import {
  DataView,
  DateCell,
  PrimaryCell,
  type DataViewColumn,
} from "@/components/shared/data-view"
import { FormDialog } from "@/components/shared/form-dialog"
import { RowActionsMenu } from "@/components/shared/row-actions-menu"
import { SectionCard } from "@/components/shared/section-card"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"
import { Textarea } from "@/components/ui/textarea"
import { useDnsProviders } from "@/features/dns-providers"
import { useSources } from "@/features/import"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { useMailHostMutations, useMailHosts } from "../../hooks/use-migration"
import { migrationMessages } from "../../migration-messages"
import type { MailHostAlias } from "../../migration-types"

type Panel = {
  kind: "issue" | "upload" | "import" | "remove"
  host: MailHostAlias
}

/** Names the mail server answers to with a valid certificate (SNI), e.g. mail.<old server>. */
export function HostsSection() {
  const t = useMessages(migrationMessages).hosts
  const query = useMailHosts()
  const [creating, setCreating] = useState(false)
  const [panel, setPanel] = useState<Panel | null>(null)
  const at = (kind: Panel["kind"], host: MailHostAlias) => () =>
    setPanel({ kind, host })

  const columns: DataViewColumn<MailHostAlias>[] = [
    {
      id: "name",
      header: t.columns.name,
      width: "minmax(12rem,2fr)",
      hideable: false,
      sortValue: (h) => h.name,
      cell: (h) => (
        <PrimaryCell
          icon={GlobeLockIcon}
          title={h.name}
          subtitle={
            h.last_error ? (
              <span className="text-error">{h.last_error}</span>
            ) : h.cert_source ? (
              t.certSource[h.cert_source]
            ) : undefined
          }
        />
      ),
    },
    {
      id: "certificate",
      header: t.columns.certificate,
      width: "max-content",
      cell: (h) =>
        h.has_certificate ? (
          <Badge size="sm" variant="success">
            <ShieldCheckIcon strokeWidth={1.5} />
            {h.issuer ?? t.certSource[h.cert_source ?? "upload"]}
          </Badge>
        ) : (
          <Badge size="sm" variant="warning">
            {t.noCertificate}
          </Badge>
        ),
    },
    {
      id: "expires",
      header: t.columns.expires,
      width: "max-content",
      hideBelow: "md",
      sortValue: (h) => h.expires_at ?? "",
      cell: (h) => <DateCell value={h.expires_at} day />,
    },
  ]

  return (
    <SectionCard
      title={t.title}
      description={t.description}
      as="div"
      bare
      actions={
        <Button variant="outline" onClick={() => setCreating(true)}>
          <PlusIcon />
          {t.add}
        </Button>
      }
    >
      <DataView
        id="mail-hosts"
        query={query}
        columns={columns}
        getRowId={(h) => h.id}
        rowLabel={(h) => h.name}
        search={(h) => h.name}
        searchPlaceholder={t.search}
        defaultSort={{ id: "name", desc: false }}
        empty={{
          icon: <GlobeLockIcon />,
          title: t.empty.title,
          description: t.empty.description,
          action: (
            <Button onClick={() => setCreating(true)}>
              <PlusIcon />
              {t.add}
            </Button>
          ),
        }}
        rowActions={(h) => (
          <RowActionsMenu
            label={t.menu(h.name)}
            actions={[
              { label: t.issue, icon: CloudIcon, onSelect: at("issue", h) },
              { label: t.upload, icon: UploadIcon, onSelect: at("upload", h) },
              {
                label: t.importCert,
                icon: DownloadIcon,
                onSelect: at("import", h),
              },
              {
                label: t.remove,
                icon: Trash2Icon,
                destructive: true,
                onSelect: at("remove", h),
              },
            ]}
          />
        )}
      />
      <CreateHostDialog open={creating} onClose={() => setCreating(false)} />
      <IssueDialog
        host={panel?.kind === "issue" ? panel.host : null}
        onClose={() => setPanel(null)}
      />
      <UploadDialog
        host={panel?.kind === "upload" ? panel.host : null}
        onClose={() => setPanel(null)}
      />
      <ImportDialog
        host={panel?.kind === "import" ? panel.host : null}
        onClose={() => setPanel(null)}
      />
      <RemoveDialog
        host={panel?.kind === "remove" ? panel.host : null}
        onClose={() => setPanel(null)}
      />
    </SectionCard>
  )
}

function CreateHostDialog({
  open,
  onClose,
}: {
  open: boolean
  onClose: () => void
}) {
  const t = useMessages(migrationMessages).hosts.create
  const { create } = useMailHostMutations()
  const errorMessage = useErrorMessage()
  const [name, setName] = useState("")
  const close = () => {
    setName("")
    create.reset()
    onClose()
  }
  return (
    <FormDialog
      open={open}
      onOpenChange={(next) => !next && close()}
      title={t.title}
      description={t.description}
      submitLabel={t.submit}
      disabled={name.trim() === ""}
      isPending={create.isPending}
      error={create.isError ? errorMessage(create.error) : null}
      onSubmit={() => create.mutate(name.trim(), { onSuccess: close })}
    >
      <Field>
        <FieldLabel htmlFor="host-name">{t.name}</FieldLabel>
        <Input
          id="host-name"
          value={name}
          placeholder="mail.old-server.com"
          autoComplete="off"
          spellCheck={false}
          autoFocus
          onChange={(e) => setName(e.target.value)}
        />
      </Field>
    </FormDialog>
  )
}

function IssueDialog({
  host,
  onClose,
}: {
  host: MailHostAlias | null
  onClose: () => void
}) {
  const t = useMessages(migrationMessages).hosts.issueDialog
  const { issue } = useMailHostMutations()
  const errorMessage = useErrorMessage()
  const providers = useDnsProviders(host !== null)
  const usable = (providers.data ?? []).filter(
    (p) => p.kind === "cloudflare" && p.has_credentials
  )
  const [chosen, setChosen] = useState<string | null>(null)
  const value = chosen ?? (usable[0] ? String(usable[0].id) : "")
  const close = () => {
    setChosen(null)
    issue.reset()
    onClose()
  }
  return (
    <FormDialog
      open={host !== null}
      onOpenChange={(next) => !next && close()}
      title={t.title(host?.name ?? "")}
      description={t.description}
      submitLabel={t.submit}
      disabled={value === ""}
      isPending={issue.isPending}
      error={issue.isError ? errorMessage(issue.error) : null}
      onSubmit={() =>
        host &&
        issue.mutate(
          { id: host.id, provider: Number(value) },
          { onSuccess: close }
        )
      }
    >
      <Field>
        <FieldLabel htmlFor="issue-provider">{t.provider}</FieldLabel>
        <Select value={value} onValueChange={setChosen}>
          <SelectTrigger id="issue-provider" className="w-full">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {usable.map((p) => (
              <SelectItem key={p.id} value={String(p.id)}>
                {p.name}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
        {usable.length === 0 && providers.isSuccess ? (
          <FieldDescription>{t.none}</FieldDescription>
        ) : null}
      </Field>
    </FormDialog>
  )
}

function UploadDialog({
  host,
  onClose,
}: {
  host: MailHostAlias | null
  onClose: () => void
}) {
  const t = useMessages(migrationMessages).hosts.uploadDialog
  const { upload } = useMailHostMutations()
  const errorMessage = useErrorMessage()
  const [key, setKey] = useState("")
  const [chain, setChain] = useState("")
  const close = () => {
    setKey("")
    setChain("")
    upload.reset()
    onClose()
  }
  return (
    <FormDialog
      open={host !== null}
      onOpenChange={(next) => !next && close()}
      title={t.title(host?.name ?? "")}
      description={t.description}
      submitLabel={t.submit}
      disabled={key.trim() === "" || chain.trim() === ""}
      isPending={upload.isPending}
      error={upload.isError ? errorMessage(upload.error) : null}
      onSubmit={() =>
        host &&
        upload.mutate(
          { id: host.id, key_pem: key.trim(), chain_pem: chain.trim() },
          { onSuccess: close }
        )
      }
    >
      <Field>
        <FieldLabel htmlFor="host-key">{t.key}</FieldLabel>
        <Textarea
          id="host-key"
          className="font-mono text-xs"
          rows={4}
          value={key}
          spellCheck={false}
          onChange={(e) => setKey(e.target.value)}
        />
      </Field>
      <Field>
        <FieldLabel htmlFor="host-chain">{t.chain}</FieldLabel>
        <Textarea
          id="host-chain"
          className="font-mono text-xs"
          rows={4}
          value={chain}
          spellCheck={false}
          onChange={(e) => setChain(e.target.value)}
        />
      </Field>
    </FormDialog>
  )
}

function ImportDialog({
  host,
  onClose,
}: {
  host: MailHostAlias | null
  onClose: () => void
}) {
  const t = useMessages(migrationMessages).hosts.importDialog
  const { importCert } = useMailHostMutations()
  const errorMessage = useErrorMessage()
  const sources = useSources()
  const list = sources.data ?? []
  const [chosen, setChosen] = useState<string | null>(null)
  const value = chosen ?? (list[0] ? String(list[0].id) : "")
  const close = () => {
    setChosen(null)
    importCert.reset()
    onClose()
  }
  return (
    <FormDialog
      open={host !== null}
      onOpenChange={(next) => !next && close()}
      title={t.title(host?.name ?? "")}
      description={t.description}
      submitLabel={t.submit}
      disabled={value === ""}
      isPending={importCert.isPending}
      error={importCert.isError ? errorMessage(importCert.error) : null}
      onSubmit={() =>
        host &&
        importCert.mutate(
          { id: host.id, source: Number(value) },
          { onSuccess: close }
        )
      }
    >
      <Field>
        <FieldLabel htmlFor="import-source">{t.source}</FieldLabel>
        <Select value={value} onValueChange={setChosen}>
          <SelectTrigger id="import-source" className="w-full">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {list.map((s) => (
              <SelectItem key={s.id} value={String(s.id)}>
                {s.name}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
        {list.length === 0 && sources.isSuccess ? (
          <FieldDescription>{t.none}</FieldDescription>
        ) : null}
      </Field>
    </FormDialog>
  )
}

function RemoveDialog({
  host,
  onClose,
}: {
  host: MailHostAlias | null
  onClose: () => void
}) {
  const t = useMessages(migrationMessages).hosts.removeDialog
  const { remove } = useMailHostMutations()
  const errorMessage = useErrorMessage()
  return (
    <ConfirmDialog
      open={host !== null}
      onOpenChange={(next) => {
        if (!next) {
          onClose()
          remove.reset()
        }
      }}
      title={t.title(host?.name ?? "")}
      description={t.description}
      submitLabel={t.submit}
      destructive
      isPending={remove.isPending}
      error={remove.isError ? errorMessage(remove.error) : null}
      onConfirm={() => host && remove.mutate(host.id, { onSuccess: onClose })}
    />
  )
}
