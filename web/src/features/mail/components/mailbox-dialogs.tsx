import { useState } from "react"

import { CopyButton } from "@/components/shared/copy-button"
import { Button } from "@/components/ui/button"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import {
  InputGroup,
  InputGroupAddon,
  InputGroupInput,
  InputGroupText,
} from "@/components/ui/input-group"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"
import { Switch } from "@/components/ui/switch"
import { Textarea } from "@/components/ui/textarea"
import { useIsOperator } from "@/features/auth"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { useMailMutations } from "../hooks/use-mail"
import { splitTargets } from "../lib/use-format-bytes"
import { mailMessages } from "../messages"
import type {
  ClientLayout,
  MailDomain,
  Mailbox,
  MailboxCredentials,
} from "../types"
import { FormDialog } from "./form-dialog"
import { LayoutField } from "./layout-dialog"

type CreateProps = {
  domains: MailDomain[]
  /** The plan's disk in MB (a quota can be at most that); 0 = no disk limit. */
  diskMb: number
  open: boolean
  onOpenChange: (open: boolean) => void
  onCreated: (c: MailboxCredentials) => void
}

/** Modal: address on one of the domains with mail, quota, optional password. */
export function CreateMailboxDialog({
  domains,
  diskMb,
  open,
  onOpenChange,
  onCreated,
}: CreateProps) {
  const t = useMessages(mailMessages)
  const d = t.createMailbox
  const { createMailbox } = useMailMutations()
  const errorMessage = useErrorMessage()
  const [domainId, setDomainId] = useState(domains[0]?.domain_id ?? 0)
  const [local, setLocal] = useState("")
  const [quota, setQuota] = useState(
    String(diskMb === 0 ? 1024 : Math.min(1024, diskMb))
  )
  const [password, setPassword] = useState("")
  const isOperator = useIsOperator()
  const [layout, setLayout] = useState<ClientLayout>("metrial")
  const domain = domains.find((x) => x.domain_id === domainId) ?? domains[0]

  function close(next: boolean) {
    onOpenChange(next)
    if (!next) {
      createMailbox.reset()
      setLocal("")
      setPassword("")
      setLayout("metrial")
    }
  }

  return (
    <FormDialog
      open={open}
      onOpenChange={close}
      title={d.title}
      description={d.description}
      submitLabel={d.submit}
      isPending={createMailbox.isPending}
      invalid={!local.trim() || !domain}
      error={createMailbox.isError ? errorMessage(createMailbox.error) : null}
      onSubmit={() =>
        createMailbox.mutate(
          {
            domainId: domain.domain_id,
            input: {
              local_part: local.trim(),
              quota_mb: Number(quota),
              ...(password ? { password } : {}),
              // Customers may not send it at all (403).
              ...(isOperator && layout !== "metrial"
                ? { client_layout: layout }
                : {}),
            },
          },
          {
            onSuccess: (created) => {
              close(false)
              onCreated(created)
            },
          }
        )
      }
    >
      {domains.length > 1 ? (
        <Field>
          <FieldLabel htmlFor="mb-domain">{d.domain}</FieldLabel>
          <Select
            value={String(domain?.domain_id ?? "")}
            onValueChange={(v) => setDomainId(Number(v))}
          >
            <SelectTrigger id="mb-domain">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {domains.map((x) => (
                <SelectItem key={x.domain_id} value={String(x.domain_id)}>
                  {x.name}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </Field>
      ) : null}
      <Field>
        <FieldLabel htmlFor="mb-local">{d.address}</FieldLabel>
        <InputGroup>
          <InputGroupInput
            id="mb-local"
            value={local}
            onChange={(e) => setLocal(e.target.value.toLowerCase())}

            placeholder="info"
            maxLength={64}
            autoComplete="off"
            autoCapitalize="off"
            spellCheck={false}
            required
            autoFocus
          />
          <InputGroupAddon align="inline-end">
            <InputGroupText>@{domain?.name}</InputGroupText>
          </InputGroupAddon>
        </InputGroup>
      </Field>
      <Field>
        <FieldLabel htmlFor="mb-quota">{d.quota}</FieldLabel>
        <Input
          id="mb-quota"
          type="number"
          min={0}
          max={diskMb > 0 ? diskMb : undefined}
          value={quota}
          onChange={(e) => setQuota(e.target.value)}
          required
        />
        <FieldDescription>
          {diskMb === 0 ? d.quotaUnlimited : d.quotaHint(`${diskMb} MB`)}
        </FieldDescription>
      </Field>
      <Field>
        <FieldLabel htmlFor="mb-password">{d.password}</FieldLabel>
        <Input
          id="mb-password"
          type="password"
          value={password}
          onChange={(e) => setPassword(e.target.value)}
          autoComplete="new-password"
          minLength={8}
          maxLength={128}
        />
        <FieldDescription>{d.passwordHint}</FieldDescription>
      </Field>
      {isOperator ? (
        <LayoutField id="mb-new-layout" value={layout} onChange={setLayout} />
      ) : null}
    </FormDialog>
  )
}

type EditProps = {
  mailbox: Mailbox
  open: boolean
  onOpenChange: (open: boolean) => void
}

/** Modal: the quota of a mailbox. */
export function QuotaDialog({ mailbox, open, onOpenChange }: EditProps) {
  const t = useMessages(mailMessages).editMailbox
  const { updateMailbox } = useMailMutations()
  const errorMessage = useErrorMessage()
  const [quota, setQuota] = useState(String(mailbox.quota_mb))

  return (
    <FormDialog
      open={open}
      onOpenChange={(next) => {
        onOpenChange(next)
        if (!next) updateMailbox.reset()
      }}
      title={t.title}
      description={mailbox.address}
      submitLabel={t.submit}
      isPending={updateMailbox.isPending}
      error={updateMailbox.isError ? errorMessage(updateMailbox.error) : null}
      onSubmit={() =>
        updateMailbox.mutate(
          { id: mailbox.id, changes: { quota_mb: Number(quota) } },
          { onSuccess: () => onOpenChange(false) }
        )
      }
    >
      <Field>
        <FieldLabel htmlFor="mb-edit-quota">{t.quota}</FieldLabel>
        <Input
          id="mb-edit-quota"
          type="number"
          min={0}
          value={quota}
          onChange={(e) => setQuota(e.target.value)}
          required
          autoFocus
        />
        <FieldDescription>{t.quotaHint}</FieldDescription>
      </Field>
    </FormDialog>
  )
}

/** Modal: the auto-reply of a mailbox. */
export function AutoReplyDialog({ mailbox, open, onOpenChange }: EditProps) {
  const t = useMessages(mailMessages).editMailbox
  const { updateMailbox } = useMailMutations()
  const errorMessage = useErrorMessage()
  const [enabled, setEnabled] = useState(mailbox.autoreply.enabled)
  const [subject, setSubject] = useState(mailbox.autoreply.subject)
  const [body, setBody] = useState(mailbox.autoreply.body)
  const [until, setUntil] = useState(mailbox.autoreply.until ?? "")

  return (
    <FormDialog
      open={open}
      onOpenChange={(next) => {
        onOpenChange(next)
        if (!next) updateMailbox.reset()
      }}
      title={t.autoreplyTitle}
      description={mailbox.address}
      submitLabel={t.submit}
      isPending={updateMailbox.isPending}
      invalid={enabled && (!subject.trim() || !body.trim())}
      error={updateMailbox.isError ? errorMessage(updateMailbox.error) : null}
      onSubmit={() =>
        updateMailbox.mutate(
          {
            id: mailbox.id,
            changes: {
              autoreply: { enabled, subject, body, until: until || null },
            },
          },
          { onSuccess: () => onOpenChange(false) }
        )
      }
    >
      <Field orientation="horizontal">
        <Switch
          id="mb-autoreply"
          checked={enabled}
          onCheckedChange={setEnabled}
        />
        <div className="flex flex-col gap-0.5">
          <FieldLabel htmlFor="mb-autoreply">{t.autoreply}</FieldLabel>
          <FieldDescription>{t.autoreplyHint}</FieldDescription>
        </div>
      </Field>
      {enabled ? (
        <>
          <Field>
            <FieldLabel htmlFor="mb-subject">{t.subject}</FieldLabel>
            <Input
              id="mb-subject"
              value={subject}
              maxLength={200}
              onChange={(e) => setSubject(e.target.value)}
              required
            />
          </Field>
          <Field>
            <FieldLabel htmlFor="mb-body">{t.body}</FieldLabel>
            <Textarea
              id="mb-body"
              value={body}
              rows={5}
              maxLength={4000}
              onChange={(e) => setBody(e.target.value)}
              required
            />
          </Field>
          <Field>
            <FieldLabel htmlFor="mb-until">{t.until}</FieldLabel>
            <Input
              id="mb-until"
              type="date"
              value={until}
              onChange={(e) => setUntil(e.target.value)}
            />
          </Field>
        </>
      ) : null}
    </FormDialog>
  )
}

/** Modal: forward copies of a mailbox's incoming mail to other addresses. */
export function ForwardDialog({ mailbox, open, onOpenChange }: EditProps) {
  const t = useMessages(mailMessages).editMailbox
  const { updateMailbox } = useMailMutations()
  const errorMessage = useErrorMessage()
  const [targets, setTargets] = useState(mailbox.forward.to.join("\n"))
  const [keepCopy, setKeepCopy] = useState(mailbox.forward.keep_copy)
  const list = splitTargets(targets)

  return (
    <FormDialog
      open={open}
      onOpenChange={(next) => {
        onOpenChange(next)
        if (!next) updateMailbox.reset()
      }}
      title={t.forwardTitle}
      description={mailbox.address}
      submitLabel={t.submit}
      isPending={updateMailbox.isPending}
      error={updateMailbox.isError ? errorMessage(updateMailbox.error) : null}
      onSubmit={() =>
        updateMailbox.mutate(
          {
            id: mailbox.id,
            changes: {
              // Without addresses the mailbox keeps its mail: the copy is always on.
              forward: {
                to: list,
                keep_copy: list.length > 0 ? keepCopy : true,
              },
            },
          },
          { onSuccess: () => onOpenChange(false) }
        )
      }
    >
      <Field>
        <FieldLabel htmlFor="mb-forward-to">{t.forwardTo}</FieldLabel>
        <Textarea
          id="mb-forward-to"
          value={targets}
          onChange={(e) => setTargets(e.target.value)}
          rows={4}
          placeholder={"name@example.com\nteam@example.org"}
          spellCheck={false}
          autoFocus
        />
        <FieldDescription>{t.forwardToHint}</FieldDescription>
      </Field>
      <Field orientation="horizontal">
        <Switch
          id="mb-forward-keep"
          checked={list.length > 0 ? keepCopy : true}
          disabled={list.length === 0}
          onCheckedChange={setKeepCopy}
        />
        <div className="flex flex-col gap-0.5">
          <FieldLabel htmlFor="mb-forward-keep">{t.forwardKeepCopy}</FieldLabel>
          <FieldDescription>{t.forwardKeepCopyHint}</FieldDescription>
        </div>
      </Field>
    </FormDialog>
  )
}

type PasswordProps = {
  mailbox: Mailbox
  open: boolean
  onOpenChange: (open: boolean) => void
  onChanged: (c: MailboxCredentials) => void
}

/** Modal: set or generate a new password. */
export function PasswordDialog({
  mailbox,
  open,
  onOpenChange,
  onChanged,
}: PasswordProps) {
  const t = useMessages(mailMessages).password
  const { password: mutation } = useMailMutations()
  const errorMessage = useErrorMessage()
  const [password, setPassword] = useState("")

  function close(next: boolean) {
    onOpenChange(next)
    if (!next) {
      mutation.reset()
      setPassword("")
    }
  }

  return (
    <FormDialog
      open={open}
      onOpenChange={close}
      title={t.title}
      description={t.description(mailbox.address)}
      submitLabel={t.submit}
      isPending={mutation.isPending}
      error={mutation.isError ? errorMessage(mutation.error) : null}
      onSubmit={() =>
        mutation.mutate(
          { id: mailbox.id, password: password || undefined },
          {
            onSuccess: (c) => {
              close(false)
              if (c.password) onChanged(c)
            },
          }
        )
      }
    >
      <Field>
        <FieldLabel htmlFor="mb-new-password">{t.password}</FieldLabel>
        <Input
          id="mb-new-password"
          type="password"
          value={password}
          onChange={(e) => setPassword(e.target.value)}
          autoComplete="new-password"
          minLength={8}
          maxLength={128}
          autoFocus
        />
        <FieldDescription>{t.hint}</FieldDescription>
      </Field>
    </FormDialog>
  )
}

/** Shows a generated password once, with copy buttons. */
export function CredentialsDialog({
  credentials,
  onClose,
}: {
  credentials: MailboxCredentials | null
  onClose: () => void
}) {
  const c = useMessages(mailMessages).credentials
  const rows = credentials
    ? [
        { label: c.address, value: credentials.address },
        { label: c.password, value: credentials.password ?? "" },
      ]
    : []

  return (
    <Dialog open={credentials !== null} onOpenChange={(o) => !o && onClose()}>
      <DialogContent className="sm:max-w-md">
        <DialogHeader>
          <DialogTitle>{c.title}</DialogTitle>
          <DialogDescription>{c.description}</DialogDescription>
        </DialogHeader>
        <dl className="divide-y divide-gray-alpha-150 rounded-xl border border-gray-alpha-150">
          {rows.map((row) => (
            <div
              key={row.label}
              className="flex min-h-11 items-center gap-3 px-4 py-2 text-sm"
            >
              <dt className="w-24 shrink-0 text-secondary">{row.label}</dt>
              <dd className="min-w-0 flex-1 text-xm break-all tabular-nums select-all">
                {row.value}
              </dd>
              <CopyButton
                value={row.value}
                label={c.copy}
                copiedLabel={c.copied}
              />
            </div>
          ))}
        </dl>
        <DialogFooter>
          <Button type="button" onClick={onClose}>
            {c.done}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
