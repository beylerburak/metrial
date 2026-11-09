import { useState, type FormEvent } from "react"
import { Link, useNavigate, useParams } from "react-router"
import { toast } from "sonner"

import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import { Spinner } from "@/components/ui/spinner"
import { useLocalizedPath, useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { useAcceptInvite, useInvite } from "../hooks/use-account"
import {
  AuthError,
  AuthLayout,
  authControlClass,
  authLabelClass,
} from "../components/auth-layout"
import { authMessages } from "../messages"

const MIN_PASSWORD = 8

/** Public page behind an invite or password-reset link. */
export function InvitePage() {
  const { token = "" } = useParams<{ token: string }>()
  const t = useMessages(authMessages).invite
  const localize = useLocalizedPath()
  const navigate = useNavigate()
  const errorMessage = useErrorMessage()
  const invite = useInvite(token)
  const accept = useAcceptInvite()
  const [problem, setProblem] = useState<string | null>(null)

  function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    const form = new FormData(event.currentTarget)
    const password = String(form.get("password") ?? "")
    const confirm = String(form.get("confirm") ?? "")
    if (password.length < MIN_PASSWORD) {
      setProblem(t.tooShort)
      return
    }
    if (password !== confirm) {
      setProblem(t.mismatch)
      return
    }
    setProblem(null)
    accept.mutate(
      { token, password },
      {
        onSuccess: () => {
          toast.success(t.done)
          void navigate(localize("/login"), { replace: true })
        },
      }
    )
  }

  const shownError =
    problem ?? (accept.isError ? errorMessage(accept.error) : null)

  const header = invite.data
    ? invite.data.purpose === "reset"
      ? { title: t.titleReset, description: t.descriptionReset }
      : {
          title: t.titleInvite,
          description: t.descriptionInvite(invite.data.name),
        }
    : null

  if (invite.isPending) {
    return (
      <AuthLayout title="">
        <div className="flex justify-center py-10">
          <Spinner className="size-5 text-secondary" />
        </div>
      </AuthLayout>
    )
  }

  if (invite.isError || !header) {
    return (
      <AuthLayout title={t.invalidTitle} description={t.invalidDescription}>
        <Button
          asChild
          variant="outline"
          className="h-[46px] w-full rounded-xl"
        >
          <Link to={localize("/login")}>{t.toLogin}</Link>
        </Button>
      </AuthLayout>
    )
  }

  return (
    <AuthLayout title={header.title} description={header.description}>
      <form onSubmit={handleSubmit} className="stack">
        {shownError ? <AuthError>{shownError}</AuthError> : null}
        <div className="stack gap-1">
          <label htmlFor="invite-email" className={authLabelClass}>
            {t.email}
          </label>
          <Input
            id="invite-email"
            type="email"
            autoComplete="username"
            value={invite.data.email}
            readOnly
            className={authControlClass}
          />
        </div>
        <div className="stack gap-1">
          <label htmlFor="invite-password" className={authLabelClass}>
            {t.password}
          </label>
          <Input
            id="invite-password"
            name="password"
            type="password"
            autoComplete="new-password"
            minLength={MIN_PASSWORD}
            required
            autoFocus
            className={authControlClass}
          />
          <p className="text-sm text-secondary">{t.hint}</p>
        </div>
        <div className="stack gap-1">
          <label htmlFor="invite-confirm" className={authLabelClass}>
            {t.confirm}
          </label>
          <Input
            id="invite-confirm"
            name="confirm"
            type="password"
            autoComplete="new-password"
            minLength={MIN_PASSWORD}
            required
            className={authControlClass}
          />
        </div>
        <Button
          type="submit"
          loading={accept.isPending}
          className="mt-4 h-[46px] w-full rounded-xl"
        >
          {t.submit}
        </Button>
      </form>
    </AuthLayout>
  )
}
