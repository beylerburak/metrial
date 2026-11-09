import { useState } from "react"
import { toast } from "sonner"

import { FormDialog } from "@/components/shared/form-dialog"
import { SegmentedControl } from "@/components/shared/segmented-control"
import {
  Field,
  FieldDescription,
  FieldLabel,
  FieldTitle,
} from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { useCreateLogin } from "../hooks/use-logins"
import { customersMessages } from "../messages"
import type { LoginInvite } from "../types"

type Mode = "invite" | "password"

/** Modal to add a login to a customer, by invite link (default) or with a password. */
export function AddLoginDialog({
  customerId,
  open,
  onOpenChange,
  onInvite,
}: {
  customerId: number
  open: boolean
  onOpenChange: (open: boolean) => void
  /** Called with the link when the server created an invite. */
  onInvite: (invite: LoginInvite, email: string) => void
}) {
  const t = useMessages(customersMessages).logins.addDialog
  const errorMessage = useErrorMessage()
  const mutation = useCreateLogin(customerId)
  const [name, setName] = useState("")
  const [email, setEmail] = useState("")
  const [mode, setMode] = useState<Mode>("invite")
  const [password, setPassword] = useState("")

  function close(next: boolean) {
    if (!next) {
      mutation.reset()
      setName("")
      setEmail("")
      setMode("invite")
      setPassword("")
    }
    onOpenChange(next)
  }

  function submit() {
    mutation.mutate(
      {
        customerId,
        name: name.trim(),
        email: email.trim(),
        ...(mode === "password" ? { password } : {}),
      },
      {
        onSuccess: ({ user, invite }) => {
          toast.success(t.added(user.name))
          close(false)
          if (invite) onInvite(invite, user.email)
        },
      }
    )
  }

  return (
    <FormDialog
      open={open}
      onOpenChange={close}
      title={t.title}
      description={t.description}
      submitLabel={t.submit}
      isPending={mutation.isPending}
      disabled={mode === "password" && password.length < 8}
      error={
        mutation.isError
          ? errorMessage(mutation.error, { 409: t.duplicate })
          : null
      }
      onSubmit={submit}
    >
      <Field>
        <FieldLabel htmlFor="login-name">{t.name}</FieldLabel>
        <Input
          id="login-name"
          required
          autoFocus
          value={name}
          onChange={(event) => setName(event.target.value)}
        />
      </Field>
      <Field>
        <FieldLabel htmlFor="login-email">{t.email}</FieldLabel>
        <Input
          id="login-email"
          type="email"
          required
          placeholder={t.emailPlaceholder}
          value={email}
          onChange={(event) => setEmail(event.target.value)}
        />
      </Field>
      <Field>
        <FieldTitle id="login-access-label">{t.access}</FieldTitle>
        <SegmentedControl
          id="login-access"
          aria-labelledby="login-access-label"
          fullWidth
          value={mode}
          onValueChange={setMode}
          options={[
            { value: "invite", label: t.invite },
            { value: "password", label: t.setPassword },
          ]}
        />
        {mode === "invite" ? (
          <FieldDescription>{t.inviteHint}</FieldDescription>
        ) : null}
      </Field>
      {mode === "password" ? (
        <Field>
          <FieldLabel htmlFor="login-password">{t.password}</FieldLabel>
          <Input
            id="login-password"
            type="password"
            autoComplete="new-password"
            minLength={8}
            required
            value={password}
            onChange={(event) => setPassword(event.target.value)}
          />
          <FieldDescription>{t.passwordHint}</FieldDescription>
        </Field>
      ) : null}
    </FormDialog>
  )
}
