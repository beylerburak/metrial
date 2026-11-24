import type { QueryKey } from "@tanstack/react-query"
import { useState } from "react"
import { toast } from "sonner"

import { ConfirmDialog } from "@/components/shared/confirm-dialog"
import { FormDialog } from "@/components/shared/form-dialog"
import { Field, FieldLabel } from "@/components/ui/field"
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

import {
  useDeleteLogin,
  useResetLoginPassword,
  useResetLoginTotp,
} from "../hooks/use-logins"
import { customersMessages } from "../messages"
import type { CustomerLogin, LoginInvite } from "../types"

type DialogProps = {
  /** The list query the login belongs to (refreshed afterwards). */
  listKey: QueryKey
  /** The login being acted on; the dialog is closed while null. */
  login: CustomerLogin | null
  onClose: () => void
}

/** Reset a login's password: a fresh reset link (default) or a password set right here. */
export function ResetPasswordDialog({
  listKey,
  login,
  onClose,
  onInvite,
}: DialogProps & { onInvite: (invite: LoginInvite, email: string) => void }) {
  const t = useMessages(customersMessages).logins
  const errorMessage = useErrorMessage()
  const mutation = useResetLoginPassword(listKey)
  const [mode, setMode] = useState<"link" | "set">("link")
  const [password, setPassword] = useState("")

  function close() {
    mutation.reset()
    setMode("link")
    setPassword("")
    onClose()
  }

  return (
    <FormDialog
      open={login !== null}
      onOpenChange={(open) => !open && close()}
      title={t.resetDialog.title(login?.name ?? "")}
      description={t.resetDialog.description}
      submitLabel={t.resetDialog.submit}
      isPending={mutation.isPending}
      disabled={mode === "set" && password.length < 8}
      error={mutation.isError ? errorMessage(mutation.error) : null}
      onSubmit={() =>
        login &&
        mutation.mutate(
          { id: login.id, ...(mode === "set" ? { password } : {}) },
          {
            onSuccess: ({ invite }) => {
              close()
              if (invite) onInvite(invite, login.email)
              else toast.success(t.resetDialog.done)
            },
          }
        )
      }
    >
      <Field>
        <FieldLabel htmlFor="reset-mode">{t.addDialog.access}</FieldLabel>
        <Select
          value={mode}
          onValueChange={(v) => setMode(v as "link" | "set")}
        >
          <SelectTrigger id="reset-mode" className="w-full">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="link">{t.resetDialog.link}</SelectItem>
            <SelectItem value="set">{t.resetDialog.set}</SelectItem>
          </SelectContent>
        </Select>
      </Field>
      {mode === "set" ? (
        <Field>
          <FieldLabel htmlFor="reset-password">
            {t.resetDialog.newPassword}
          </FieldLabel>
          <Input
            id="reset-password"
            type="password"
            autoComplete="new-password"
            minLength={8}
            required
            value={password}
            onChange={(event) => setPassword(event.target.value)}
          />
        </Field>
      ) : null}
    </FormDialog>
  )
}

export function ResetTotpDialog({ listKey, login, onClose }: DialogProps) {
  const t = useMessages(customersMessages).logins.totpDialog
  const errorMessage = useErrorMessage()
  const mutation = useResetLoginTotp(listKey)

  return (
    <ConfirmDialog
      open={login !== null}
      onOpenChange={(open) => {
        if (!open) {
          onClose()
          mutation.reset()
        }
      }}
      title={t.title}
      description={t.description(login?.name ?? "")}
      submitLabel={t.submit}
      isPending={mutation.isPending}
      error={mutation.isError ? errorMessage(mutation.error) : null}
      onConfirm={() =>
        login &&
        mutation.mutate(login.id, {
          onSuccess: () => {
            toast.success(t.done)
            onClose()
          },
        })
      }
    />
  )
}

export function DeleteLoginDialog({ listKey, login, onClose }: DialogProps) {
  const t = useMessages(customersMessages).logins.deleteDialog
  const errorMessage = useErrorMessage()
  const mutation = useDeleteLogin(listKey)

  return (
    <ConfirmDialog
      open={login !== null}
      onOpenChange={(open) => {
        if (!open) {
          onClose()
          mutation.reset()
        }
      }}
      title={t.title}
      description={t.description(login?.name ?? "")}
      submitLabel={t.submit}
      destructive
      isPending={mutation.isPending}
      error={mutation.isError ? errorMessage(mutation.error) : null}
      onConfirm={() =>
        login &&
        mutation.mutate(login.id, {
          onSuccess: () => {
            toast.success(t.done(login.name))
            onClose()
          },
        })
      }
    />
  )
}
