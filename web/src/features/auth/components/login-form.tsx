import { useState, type FormEvent } from "react"

import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import { useMessages } from "@/i18n"
import { ApiError } from "@/lib/api-client"
import { useErrorMessage } from "@/lib/use-error-message"

import { useLogin } from "../hooks/use-login"
import { authMessages } from "../messages"
import {
  AuthError,
  AuthLayout,
  PasswordInput,
  authControlClass,
  authLabelClass,
} from "./auth-layout"

type Step =
  { kind: "password" } | { kind: "totp"; email: string; password: string }

export function LoginForm() {
  const loginMutation = useLogin()
  const t = useMessages(authMessages)
  const errorMessage = useErrorMessage()
  const [step, setStep] = useState<Step>({ kind: "password" })

  const error = loginMutation.error
  const code = error instanceof ApiError ? error.code : undefined
  // `totp_required` is the prompt for the second step, not a failure.
  const showError = loginMutation.isError && code !== "totp_required"

  function message(): string {
    if (error instanceof ApiError) {
      if (code === "too_many_attempts") {
        return t.tooManyAttempts(error.retryAfter ?? 0)
      }
      if (code === "invalid_totp") return t.totp.invalid
    }
    return errorMessage(error, { 401: t.invalidCredentials })
  }

  function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    const form = new FormData(event.currentTarget)
    if (step.kind === "totp") {
      loginMutation.mutate({
        email: step.email,
        password: step.password,
        totp: String(form.get("totp") ?? "").trim(),
      })
      return
    }
    const email = String(form.get("email") ?? "")
    const password = String(form.get("password") ?? "")
    loginMutation.mutate(
      { email, password },
      {
        onError: (failure) => {
          if (failure instanceof ApiError && failure.code === "totp_required") {
            setStep({ kind: "totp", email, password })
          }
        },
      }
    )
  }

  function backToPassword() {
    loginMutation.reset()
    setStep({ kind: "password" })
  }

  const asksForCode = step.kind === "totp"

  return (
    <AuthLayout
      title={asksForCode ? t.totp.title : t.title}
      description={asksForCode ? t.totp.description : undefined}
      footer={
        asksForCode ? undefined : (
          <span className="text-secondary">{t.forgot}</span>
        )
      }
    >
      <form onSubmit={handleSubmit} className="stack">
        {showError ? <AuthError>{message()}</AuthError> : null}
        {asksForCode ? (
          <div className="stack gap-1">
            <label htmlFor="totp" className={authLabelClass}>
              {t.totp.label}
            </label>
            <Input
              id="totp"
              name="totp"
              inputMode="text"
              autoComplete="one-time-code"
              required
              autoFocus
              className={`${authControlClass} tracking-widest tabular-nums`}
            />
          </div>
        ) : (
          <>
            <div className="stack gap-1">
              <label htmlFor="email" className={authLabelClass}>
                {t.email}
              </label>
              <Input
                id="email"
                name="email"
                type="email"
                autoComplete="username"
                placeholder={t.emailPlaceholder}
                required
                autoFocus
                className={authControlClass}
              />
            </div>
            <div className="stack gap-1">
              <label htmlFor="password" className={authLabelClass}>
                {t.password}
              </label>
              <PasswordInput
                id="password"
                name="password"
                autoComplete="current-password"
                required
              />
            </div>
          </>
        )}
        <Button
          type="submit"
          loading={loginMutation.isPending}
          className="mt-4 h-[46px] w-full rounded-xl"
        >
          {asksForCode ? t.totp.submit : t.submit}
        </Button>
        {asksForCode ? (
          <Button
            type="button"
            variant="ghost"
            className="mt-2 h-[46px] w-full rounded-xl"
            disabled={loginMutation.isPending}
            onClick={backToPassword}
          >
            {t.totp.back}
          </Button>
        ) : null}
      </form>
    </AuthLayout>
  )
}
