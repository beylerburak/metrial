import { useState } from "react"
import { toast } from "sonner"

import { FormDialog } from "@/components/shared/form-dialog"
import { Field, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { useMessages } from "@/i18n"
import { ApiError } from "@/lib/api-client"
import { useErrorMessage } from "@/lib/use-error-message"

import { useChangePassword } from "../hooks/use-account"
import { authMessages } from "../messages"

type Props = { open: boolean; onOpenChange: (open: boolean) => void }

const EMPTY = { current: "", password: "", confirm: "" }

/** Modal to change the signed-in user's own password. */
export function PasswordDialog({ open, onOpenChange }: Props) {
  const t = useMessages(authMessages).changePassword
  const invite = useMessages(authMessages).invite
  const errorMessage = useErrorMessage()
  const mutation = useChangePassword()
  const [values, setValues] = useState(EMPTY)
  const [problem, setProblem] = useState<string | null>(null)

  function close(next: boolean) {
    if (!next) {
      mutation.reset()
      setProblem(null)
      setValues(EMPTY)
    }
    onOpenChange(next)
  }

  function submit() {
    if (values.password.length < 8) return setProblem(invite.tooShort)
    if (values.password !== values.confirm) return setProblem(invite.mismatch)
    setProblem(null)
    mutation.mutate(
      { current: values.current, password: values.password },
      {
        onSuccess: () => {
          toast.success(t.done)
          close(false)
        },
      }
    )
  }

  const field = (name: keyof typeof EMPTY) => ({
    value: values[name],
    onChange: (event: React.ChangeEvent<HTMLInputElement>) =>
      setValues((prev) => ({ ...prev, [name]: event.target.value })),
  })

  const error =
    problem ??
    (mutation.isError
      ? mutation.error instanceof ApiError &&
        mutation.error.code === "wrong_password"
        ? t.wrongCurrent
        : errorMessage(mutation.error)
      : null)

  return (
    <FormDialog
      open={open}
      onOpenChange={close}
      title={t.title}
      description={t.description}
      submitLabel={t.submit}
      isPending={mutation.isPending}
      error={error}
      onSubmit={submit}
    >
      <Field>
        <FieldLabel htmlFor="pw-current">{t.current}</FieldLabel>
        <Input
          id="pw-current"
          type="password"
          autoComplete="current-password"
          required
          autoFocus
          {...field("current")}
        />
      </Field>
      <Field>
        <FieldLabel htmlFor="pw-next">{t.next}</FieldLabel>
        <Input
          id="pw-next"
          type="password"
          autoComplete="new-password"
          minLength={8}
          required
          {...field("password")}
        />
      </Field>
      <Field>
        <FieldLabel htmlFor="pw-confirm">{t.confirm}</FieldLabel>
        <Input
          id="pw-confirm"
          type="password"
          autoComplete="new-password"
          minLength={8}
          required
          {...field("confirm")}
        />
      </Field>
    </FormDialog>
  )
}
