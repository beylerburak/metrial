import { KeyRoundIcon } from "lucide-react"
import { useState, type ReactNode } from "react"

import { SidePeekForm } from "@/components/shared/side-peek"
import { Input } from "@/components/ui/input"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"
import { useCustomers } from "@/features/customers"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { useCreateToken } from "../hooks/use-tokens"
import { validTokenName } from "../lib/mcp-snippet"
import { tokensMessages } from "../messages"
import type { CreatedToken, TokenExpiry } from "../types"

const ADMIN = "admin"
const EXPIRIES: TokenExpiry[] = ["never", "30d", "90d", "1y"]

/** Label (+ one muted line) on the left, a control on the right: "Expire after" row. */
function SettingLine({
  id,
  label,
  hint,
  className,
  children,
}: {
  id: string
  label: string
  hint: string
  className?: string
  children: ReactNode
}) {
  return (
    <div
      className={`flex items-center justify-between gap-4 ${className ?? ""}`}
    >
      <div className="flex min-w-0 flex-col">
        <label htmlFor={id} className="text-sm font-medium text-foreground">
          {label}
        </label>
        <p className="text-sm text-secondary">{hint}</p>
      </div>
      {children}
    </div>
  )
}

/**
 * "Create token" side panel (512px): name field, then
 * label-left / select-right rows; hands the created token to `onCreated`.
 */
export function CreateTokenPanel({
  open,
  onOpenChange,
  onCreated,
}: {
  open: boolean
  onOpenChange: (open: boolean) => void
  onCreated: (token: CreatedToken) => void
}) {
  const t = useMessages(tokensMessages)
  const f = t.form
  const errorMessage = useErrorMessage()
  const mutation = useCreateToken()
  const customers = useCustomers({ enabled: open })
  const [name, setName] = useState("")
  const [scope, setScope] = useState(ADMIN)
  const [expires, setExpires] = useState<TokenExpiry>("never")
  const invalid = name !== "" && !validTokenName(name)

  function reset() {
    mutation.reset()
    setName("")
    setScope(ADMIN)
    setExpires("never")
  }

  return (
    <SidePeekForm
      open={open}
      onOpenChange={onOpenChange}
      onClose={reset}
      width="sm"
      icon={KeyRoundIcon}
      title={f.title}
      description={f.description}
      submitLabel={f.submit}
      submitDisabled={!validTokenName(name)}
      isPending={mutation.isPending}
      error={
        mutation.isError
          ? errorMessage(mutation.error, { 409: f.duplicate })
          : null
      }
      onSubmit={async () => {
        const created = await mutation.mutateAsync({
          name,
          customer_id: scope === ADMIN ? null : Number(scope),
          expires,
        })
        onCreated(created)
      }}
    >
      {/* An inline label in a 16px/24px block, so its line is 24px tall
          and the input (mt-1) starts 28px under the field's top. */}
      <div className="text-base">
        <label
          htmlFor="token-name"
          className="text-sm font-medium text-foreground"
        >
          {f.name}
        </label>
        <Input
          id="token-name"
          className="mt-1"
          value={name}
          maxLength={40}
          autoComplete="off"
          placeholder={f.namePlaceholder}
          aria-invalid={invalid || undefined}
          aria-describedby="token-name-hint"
          onChange={(event) => setName(event.target.value.toLowerCase())}
          autoFocus
          required
        />
        <p
          id="token-name-hint"
          className={`mt-1.5 text-sm ${invalid ? "text-error" : "text-secondary"}`}
        >
          {invalid ? f.invalidName : f.nameHint}
        </p>

        <SettingLine
          id="token-expires"
          label={f.expires}
          hint={f.expiresHint}
          className="pt-10"
        >
          <Select
            value={expires}
            onValueChange={(value) => setExpires(value as TokenExpiry)}
          >
            <SelectTrigger id="token-expires" className="w-[180px] shrink-0">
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
        </SettingLine>

        <SettingLine
          id="token-scope"
          label={f.scope}
          hint={f.scopeHint}
          className="pt-4"
        >
          <Select value={scope} onValueChange={setScope}>
            <SelectTrigger id="token-scope" className="w-[180px] shrink-0">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value={ADMIN}>{f.adminScope}</SelectItem>
              {(customers.data ?? []).map((c) => (
                <SelectItem key={c.id} value={String(c.id)}>
                  {c.name}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </SettingLine>
      </div>
    </SidePeekForm>
  )
}
