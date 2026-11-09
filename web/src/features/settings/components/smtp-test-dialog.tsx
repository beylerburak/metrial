import { SendIcon } from "lucide-react"
import { useState } from "react"
import { toast } from "sonner"

import { FormDialog } from "@/components/shared/form-dialog"
import { Button } from "@/components/ui/button"
import { Field, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { useSmtpTest } from "../hooks/use-settings"
import { settingsMessages } from "../messages"

/** "Send test email" button with its small recipient modal. */
export function SmtpTestButton({ disabled }: { disabled?: boolean }) {
  const t = useMessages(settingsMessages).smtpTest
  const errorMessage = useErrorMessage()
  const mutation = useSmtpTest()
  const [open, setOpen] = useState(false)
  const [to, setTo] = useState("")

  function change(next: boolean) {
    if (!next) mutation.reset()
    setOpen(next)
  }

  return (
    <>
      <Button
        variant="outline"
        disabled={disabled}
        onClick={() => setOpen(true)}
      >
        <SendIcon />
        {t.button}
      </Button>
      <FormDialog
        open={open}
        onOpenChange={change}
        title={t.title}
        description={t.description}
        submitLabel={t.submit}
        isPending={mutation.isPending}
        disabled={!to.includes("@")}
        error={mutation.isError ? errorMessage(mutation.error) : null}
        onSubmit={() =>
          mutation.mutate(to.trim(), {
            onSuccess: (result) => {
              toast.success(t.sent(result.to))
              change(false)
            },
          })
        }
      >
        <Field>
          <FieldLabel htmlFor="smtp-test-to">{t.to}</FieldLabel>
          <Input
            id="smtp-test-to"
            type="email"
            value={to}
            onChange={(event) => setTo(event.target.value)}
            autoFocus
            required
          />
        </Field>
      </FormDialog>
    </>
  )
}
