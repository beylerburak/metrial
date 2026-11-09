import { useState, type FormEvent } from "react"
import { toast } from "sonner"

import { Button } from "@/components/ui/button"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { useSetAcmeEmail } from "../hooks/use-setup"
import { setupMessages } from "../messages"
import type { AcmeStep as AcmeStepData } from "../types"
import { CheckItem, CheckList } from "./check-list"

/** Let's Encrypt contact: the check and one email field. */
export function AcmeStep({ step }: { step: AcmeStepData }) {
  const t = useMessages(setupMessages)
  const a = t.acme
  const errorMessage = useErrorMessage()
  const save = useSetAcmeEmail()
  const [email, setEmail] = useState(step.email ?? "")

  const saved = step.source === "db" && step.email
  const fromEnv = step.source !== "db" && step.email

  function submit(event: FormEvent) {
    event.preventDefault()
    save.mutate(email.trim(), { onSuccess: () => toast.success(a.saved) })
  }

  return (
    <>
      <CheckList title={t.panel.checks}>
        <CheckItem
          level={saved ? "ok" : "warn"}
          title={t.steps.acme_email.title}
          detail={
            saved
              ? a.ok(step.email ?? "")
              : fromEnv
                ? a.env(step.email ?? "")
                : a.unset
          }
        />
      </CheckList>
      <form onSubmit={submit} className="flex flex-col gap-4">
        <Field>
          <FieldLabel htmlFor="setup-acme-email">{a.email}</FieldLabel>
          <Input
            id="setup-acme-email"
            type="email"
            value={email}
            onChange={(e) => setEmail(e.target.value)}
            placeholder={a.placeholder}
            autoComplete="email"
            required
          />
          <FieldDescription className="text-sm text-secondary">
            {a.hint}
          </FieldDescription>
        </Field>
        {save.isError ? (
          <p className="text-sm text-error">{errorMessage(save.error)}</p>
        ) : null}
        <div>
          <Button type="submit" loading={save.isPending}>
            {t.save}
          </Button>
        </div>
      </form>
    </>
  )
}
