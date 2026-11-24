import { useState } from "react"

import { FormDialog } from "@/components/shared/form-dialog"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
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

import { useCreateAccountToken } from "../hooks/use-tokens"
import { validTokenName } from "../lib/mcp-snippet"
import { tokensMessages } from "../messages"
import type { CreatedToken, TokenExpiry } from "../types"

const EXPIRIES: TokenExpiry[] = ["never", "30d", "90d", "1y"]

/** Small modal to create an own token (name and expiry); hands the created token to `onCreated`. */
export function CreateAccountTokenDialog({
  open,
  onOpenChange,
  onCreated,
}: {
  open: boolean
  onOpenChange: (open: boolean) => void
  onCreated: (token: CreatedToken) => void
}) {
  const t = useMessages(tokensMessages).account.form
  const f = useMessages(tokensMessages).form
  const errorMessage = useErrorMessage()
  const mutation = useCreateAccountToken()
  const [name, setName] = useState("")
  const [expires, setExpires] = useState<TokenExpiry>("never")
  const invalid = name !== "" && !validTokenName(name)

  function close(next: boolean) {
    if (!next) {
      mutation.reset()
      setName("")
      setExpires("never")
    }
    onOpenChange(next)
  }

  return (
    <FormDialog
      open={open}
      onOpenChange={close}
      title={t.title}
      description={t.description}
      submitLabel={t.submit}
      disabled={!validTokenName(name)}
      isPending={mutation.isPending}
      error={
        mutation.isError
          ? errorMessage(mutation.error, { 409: f.duplicate })
          : null
      }
      onSubmit={() =>
        mutation.mutate(
          { name, expires },
          {
            onSuccess: (created) => {
              close(false)
              onCreated(created)
            },
          }
        )
      }
    >
      <Field>
        <FieldLabel htmlFor="account-token-name">{f.name}</FieldLabel>
        <Input
          id="account-token-name"
          value={name}
          maxLength={40}
          autoComplete="off"
          autoFocus
          required
          placeholder={f.namePlaceholder}
          aria-invalid={invalid || undefined}
          onChange={(event) => setName(event.target.value.toLowerCase())}
        />
        <FieldDescription className={invalid ? "text-error" : undefined}>
          {invalid ? f.invalidName : f.nameHint}
        </FieldDescription>
      </Field>
      <Field>
        <FieldLabel htmlFor="account-token-expires">{f.expires}</FieldLabel>
        <Select
          value={expires}
          onValueChange={(value) => setExpires(value as TokenExpiry)}
        >
          <SelectTrigger id="account-token-expires" className="w-full">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {EXPIRIES.map((value) => (
              <SelectItem key={value} value={value}>
                {f.expiry[value]}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
        <FieldDescription>{f.expiresHint}</FieldDescription>
      </Field>
    </FormDialog>
  )
}
