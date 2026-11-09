import { useState } from "react"

import { BellRingIcon } from "lucide-react"

import { SidePeekForm } from "@/components/shared/side-peek"
import { Checkbox } from "@/components/ui/checkbox"
import { Switch } from "@/components/ui/switch"
import {
  Field,
  FieldDescription,
  FieldError,
  FieldLabel,
} from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { useCreateChannel, useUpdateChannel } from "../hooks/use-channels"
import { channelsMessages } from "../messages"
import type {
  ChannelChanges,
  ChannelKind,
  NewChannel,
  NotificationChannel,
} from "../types"

const KINDS: ChannelKind[] = ["email", "webhook", "telegram"]
const NAME_PATTERN = /^[a-z0-9._-]{1,40}$/

/** Create (no `channel`) or edit one channel in the right side peek (512px). Closed when `open` is false. */
export function ChannelDialog({
  open,
  channel,
  onClose,
}: {
  open: boolean
  channel: NotificationChannel | null
  onClose: () => void
}) {
  return open ? (
    <ChannelForm
      key={channel?.id ?? "new"}
      channel={channel}
      onClose={onClose}
    />
  ) : null
}

function ChannelForm({
  channel,
  onClose,
}: {
  channel: NotificationChannel | null
  onClose: () => void
}) {
  const t = useMessages(channelsMessages)
  const f = t.form
  const errorMessage = useErrorMessage()
  const create = useCreateChannel()
  const update = useUpdateChannel()
  const mutation = channel ? update : create
  const [name, setName] = useState(channel?.name ?? "")
  const [kind, setKind] = useState<ChannelKind>(channel?.kind ?? "email")
  const [to, setTo] = useState(channel?.to ?? "")
  const [url, setUrl] = useState(channel?.url ?? "")
  const [secret, setSecret] = useState("")
  const [clearSecret, setClearSecret] = useState(false)
  const [botToken, setBotToken] = useState("")
  const [chatId, setChatId] = useState(channel?.chat_id ?? "")
  const [enabled, setEnabled] = useState(channel?.enabled ?? true)
  const invalidName = name !== "" && !NAME_PATTERN.test(name)

  const ready =
    NAME_PATTERN.test(name) &&
    (kind === "email"
      ? to.trim() !== ""
      : kind === "webhook"
        ? url.trim() !== ""
        : chatId.trim() !== "" && (channel !== null || botToken.trim() !== ""))

  function close() {
    mutation.reset()
    onClose()
  }

  function submit(): Promise<unknown> {
    if (channel) {
      const changes: ChannelChanges = { name, enabled }
      if (kind === "email") changes.to = to.trim()
      if (kind === "webhook") {
        changes.url = url.trim()
        if (clearSecret) changes.secret = ""
        else if (secret) changes.secret = secret
      }
      if (kind === "telegram") {
        changes.chat_id = chatId.trim()
        if (botToken) changes.bot_token = botToken.trim()
      }
      return update.mutateAsync({ id: channel.id, changes })
    }
    const input: NewChannel = { name, kind, enabled }
    if (kind === "email") input.to = to.trim()
    if (kind === "webhook") {
      input.url = url.trim()
      if (secret) input.secret = secret
    }
    if (kind === "telegram") {
      input.chat_id = chatId.trim()
      input.bot_token = botToken.trim()
    }
    return create.mutateAsync(input)
  }

  return (
    <SidePeekForm
      open
      width="sm"
      icon={BellRingIcon}
      onOpenChange={(next) => !next && close()}
      title={channel ? f.editTitle(channel.name) : f.createTitle}
      description={f.description}
      submitLabel={channel ? f.save : f.submit}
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
      <Field data-invalid={invalidName || undefined}>
        <FieldLabel htmlFor="channel-name">{f.name}</FieldLabel>
        <Input
          id="channel-name"
          value={name}
          maxLength={40}
          autoComplete="off"
          aria-invalid={invalidName || undefined}
          onChange={(event) => setName(event.target.value.toLowerCase())}
          autoFocus
          required
        />
        {invalidName ? (
          <FieldError>{f.invalidName}</FieldError>
        ) : (
          <FieldDescription>{f.nameHint}</FieldDescription>
        )}
      </Field>
      <Field>
        <FieldLabel htmlFor="channel-kind">{f.kind}</FieldLabel>
        <Select
          value={kind}
          disabled={channel !== null}
          onValueChange={(value) => setKind(value as ChannelKind)}
        >
          <SelectTrigger id="channel-kind" className="w-full">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {KINDS.map((k) => (
              <SelectItem key={k} value={k}>
                {t.kinds[k]}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      </Field>
      {kind === "email" ? (
        <Field>
          <FieldLabel htmlFor="channel-to">{f.to}</FieldLabel>
          <Input
            id="channel-to"
            value={to}
            autoComplete="off"
            placeholder="ops@example.com"
            onChange={(event) => setTo(event.target.value)}
          />
          <FieldDescription>{f.toHint}</FieldDescription>
        </Field>
      ) : null}
      {kind === "webhook" ? (
        <>
          <Field>
            <FieldLabel htmlFor="channel-url">{f.url}</FieldLabel>
            <Input
              id="channel-url"
              type="url"
              value={url}
              autoComplete="off"
              placeholder="https://hooks.example.com/metrial"
              onChange={(event) => setUrl(event.target.value)}
            />
            <FieldDescription>{f.urlHint}</FieldDescription>
          </Field>
          <Field>
            <FieldLabel htmlFor="channel-secret">{f.secret}</FieldLabel>
            <Input
              id="channel-secret"
              type="password"
              value={secret}
              autoComplete="new-password"
              disabled={clearSecret}
              onChange={(event) => setSecret(event.target.value)}
            />
            <FieldDescription>
              {channel?.has_secret ? f.secretKeep : f.secretHint}
            </FieldDescription>
            {channel?.has_secret ? (
              <label className="flex items-center gap-2 text-sm">
                <Checkbox
                  checked={clearSecret}
                  onCheckedChange={(value) => setClearSecret(value === true)}
                />
                {f.secretClear}
              </label>
            ) : null}
          </Field>
        </>
      ) : null}
      {kind === "telegram" ? (
        <>
          <Field>
            <FieldLabel htmlFor="channel-token">{f.botToken}</FieldLabel>
            <Input
              id="channel-token"
              type="password"
              value={botToken}
              autoComplete="new-password"
              onChange={(event) => setBotToken(event.target.value)}
            />
            <FieldDescription>
              {channel ? f.botTokenKeep : f.botTokenHint}
            </FieldDescription>
          </Field>
          <Field>
            <FieldLabel htmlFor="channel-chat">{f.chatId}</FieldLabel>
            <Input
              id="channel-chat"
              value={chatId}
              autoComplete="off"
              onChange={(event) => setChatId(event.target.value)}
            />
            <FieldDescription>{f.chatIdHint}</FieldDescription>
          </Field>
        </>
      ) : null}
      <label className="flex items-center justify-between gap-4 text-sm font-medium">
        {f.enabled}
        <Switch checked={enabled} onCheckedChange={setEnabled} />
      </label>
    </SidePeekForm>
  )
}
