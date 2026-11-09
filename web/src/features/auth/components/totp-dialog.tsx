import { CircleAlertIcon } from "lucide-react"
import { useState, type FormEvent } from "react"
import { toast } from "sonner"

import { CopyButton } from "@/components/shared/copy-button"
import { Alert, AlertDescription } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import { Field, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { Spinner } from "@/components/ui/spinner"
import { commonMessages, useMessages } from "@/i18n"
import { ApiError } from "@/lib/api-client"
import { useErrorMessage } from "@/lib/use-error-message"

import {
  useConfirmTotp,
  useDisableTotp,
  useEnrollTotp,
} from "../hooks/use-account"
import { useSession } from "../hooks/use-session"
import { authMessages } from "../messages"

type Props = { open: boolean; onOpenChange: (open: boolean) => void }

/** Rendered on white so the code scans in the dark theme too. */
function QrCode({ svg, alt }: { svg: string; alt: string }) {
  return (
    <img
      alt={alt}
      src={`data:image/svg+xml;utf8,${encodeURIComponent(svg)}`}
      className="size-44 rounded-md bg-white p-3"
    />
  )
}

/** Dialog to turn two-factor authentication on (QR, code, recovery codes) or off. */
export function TotpDialog({ open, onOpenChange }: Props) {
  const t = useMessages(authMessages).twoFactor
  const common = useMessages(commonMessages)
  const errorMessage = useErrorMessage()
  const enabled = useSession().data?.totp_enabled ?? false
  const enroll = useEnrollTotp()
  const confirm = useConfirmTotp()
  const disable = useDisableTotp()
  const [code, setCode] = useState("")
  const [password, setPassword] = useState("")
  // Kept apart from `enabled`: the session refetch flips it while the codes are still on screen.
  const [recoveryCodes, setRecoveryCodes] = useState<string[] | null>(null)

  function close(next: boolean) {
    if (!next) {
      enroll.reset()
      confirm.reset()
      disable.reset()
      setCode("")
      setPassword("")
      setRecoveryCodes(null)
    }
    onOpenChange(next)
  }

  function handleConfirm(event: FormEvent) {
    event.preventDefault()
    confirm.mutate(code.trim(), {
      onSuccess: (result) => {
        setRecoveryCodes(result.recovery_codes)
        toast.success(t.turnedOn)
      },
    })
  }

  function handleDisable(event: FormEvent) {
    event.preventDefault()
    disable.mutate(password, {
      onSuccess: () => {
        toast.success(t.disabledDone)
        close(false)
      },
    })
  }

  const confirmError = confirm.isError
    ? confirm.error instanceof ApiError && confirm.error.code === "invalid_totp"
      ? t.invalidCode
      : errorMessage(confirm.error, { 401: t.invalidCode })
    : null
  const disableError = disable.isError
    ? disable.error instanceof ApiError &&
      disable.error.code === "wrong_password"
      ? t.wrongPassword
      : errorMessage(disable.error)
    : null

  let body
  let footer
  if (recoveryCodes) {
    const text = recoveryCodes.join("\n")
    body = (
      <div className="flex flex-col gap-3">
        <p className="text-sm font-medium">{t.recoveryTitle}</p>
        <p className="text-sm text-muted-foreground">{t.recoveryDescription}</p>
        <div className="flex items-start justify-between gap-2 rounded-card-inner border border-gray-alpha-200 bg-gray-alpha-50 p-3">
          <ul className="m-0 grid list-none grid-cols-2 gap-x-6 gap-y-1 p-0 font-mono text-sm">
            {recoveryCodes.map((item) => (
              <li key={item}>{item}</li>
            ))}
          </ul>
          <CopyButton
            value={text}
            label={t.copyCodes}
            copiedLabel={t.copiedCodes}
          />
        </div>
      </div>
    )
    footer = (
      <Button type="button" onClick={() => close(false)}>
        {t.done}
      </Button>
    )
  } else if (enabled) {
    body = (
      <form
        id="totp-disable-form"
        onSubmit={handleDisable}
        className="flex flex-col gap-4"
      >
        <p className="text-sm">{t.enabled}</p>
        <p className="text-sm text-muted-foreground">{t.enabledHint}</p>
        {disableError ? (
          <Alert variant="destructive">
            <CircleAlertIcon />
            <AlertDescription>{disableError}</AlertDescription>
          </Alert>
        ) : null}
        <Field>
          <FieldLabel htmlFor="totp-disable-password">
            {t.disablePassword}
          </FieldLabel>
          <Input
            id="totp-disable-password"
            type="password"
            autoComplete="current-password"
            required
            value={password}
            onChange={(event) => setPassword(event.target.value)}
          />
        </Field>
      </form>
    )
    footer = (
      <>
        <Button type="button" variant="outline" onClick={() => close(false)}>
          {common.close}
        </Button>
        <Button
          type="submit"
          form="totp-disable-form"
          variant="destructive"
          disabled={disable.isPending || password === ""}
        >
          {disable.isPending ? <Spinner /> : null}
          {t.disable}
        </Button>
      </>
    )
  } else if (enroll.data) {
    body = (
      <form
        id="totp-confirm-form"
        onSubmit={handleConfirm}
        className="flex flex-col gap-4"
      >
        <p className="text-sm text-muted-foreground">{t.scan}</p>
        <div className="flex justify-center">
          <QrCode svg={enroll.data.qr_svg} alt={t.qrAlt} />
        </div>
        <div className="flex flex-col gap-1">
          <span className="text-caption text-muted-foreground">{t.secret}</span>
          <div className="flex items-center justify-between gap-2 rounded-control bg-gray-alpha-100 px-3 py-1.5">
            <code className="min-w-0 font-mono text-sm break-all">
              {enroll.data.secret}
            </code>
            <CopyButton
              value={enroll.data.secret}
              label={t.copyCodes}
              copiedLabel={t.copiedCodes}
            />
          </div>
        </div>
        {confirmError ? (
          <Alert variant="destructive">
            <CircleAlertIcon />
            <AlertDescription>{confirmError}</AlertDescription>
          </Alert>
        ) : null}
        <Field>
          <FieldLabel htmlFor="totp-confirm-code">{t.code}</FieldLabel>
          <Input
            id="totp-confirm-code"
            inputMode="numeric"
            autoComplete="one-time-code"
            maxLength={6}
            required
            autoFocus
            value={code}
            onChange={(event) => setCode(event.target.value)}
            className="font-mono tracking-widest"
          />
        </Field>
      </form>
    )
    footer = (
      <>
        <Button type="button" variant="outline" onClick={() => close(false)}>
          {common.cancel}
        </Button>
        <Button
          type="submit"
          form="totp-confirm-form"
          disabled={confirm.isPending || code.trim().length < 6}
        >
          {confirm.isPending ? <Spinner /> : null}
          {t.confirm}
        </Button>
      </>
    )
  } else {
    body = (
      <div className="flex flex-col gap-4">
        <p className="text-sm">{t.disabled}</p>
        {enroll.isError ? (
          <Alert variant="destructive">
            <CircleAlertIcon />
            <AlertDescription>{errorMessage(enroll.error)}</AlertDescription>
          </Alert>
        ) : null}
      </div>
    )
    footer = (
      <>
        <Button type="button" variant="outline" onClick={() => close(false)}>
          {common.close}
        </Button>
        <Button
          type="button"
          disabled={enroll.isPending}
          onClick={() => enroll.mutate()}
        >
          {enroll.isPending ? <Spinner /> : null}
          {t.enable}
        </Button>
      </>
    )
  }

  return (
    <Dialog open={open} onOpenChange={close}>
      <DialogContent className="gap-0 p-0 sm:max-w-md">
        <DialogHeader className="gap-1.5 p-6 pb-4">
          <DialogTitle className="text-lg leading-[1.625rem] font-medium">
            {t.title}
          </DialogTitle>
          <DialogDescription>{t.description}</DialogDescription>
        </DialogHeader>
        <div className="px-6 pb-4">{body}</div>
        <DialogFooter className="px-6 pb-6">{footer}</DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
