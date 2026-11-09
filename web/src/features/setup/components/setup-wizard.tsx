import { SkipForwardIcon } from "lucide-react"
import { useState } from "react"
import { useNavigate, useSearchParams } from "react-router"
import { toast } from "sonner"

import { Callout } from "@/components/shared/callout"
import { Button } from "@/components/ui/button"
import { useLocalizedPath, useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { useCompleteSetup, useSkipStep } from "../hooks/use-setup"
import {
  firstOpenStep,
  isWizardKey,
  STEP_PARAM,
  wizardKeys,
  type WizardKey,
} from "../lib/wizard"
import { setupMessages } from "../messages"
import type { SetupStatus } from "../types"
import { AcmeStep } from "./acme-step"
import { CustomerStep } from "./customer-step"
import { DefaultsStep } from "./defaults-step"
import { MailHostStep } from "./mail-host-step"
import { PanelAddressStep } from "./panel-address-step"
import { PublicAddressStep } from "./public-address-step"
import { StepNav } from "./step-nav"
import { SummaryStep } from "./summary-step"

function StepContent({
  active,
  status,
  onOpen,
}: {
  active: WizardKey
  status: SetupStatus
  onOpen: (key: WizardKey) => void
}) {
  switch (active) {
    case "public_address":
      return <PublicAddressStep step={status.public_address} />
    case "panel_address":
      return <PanelAddressStep step={status.panel} />
    case "mail_host":
      return <MailHostStep step={status.mail} />
    case "acme_email":
      return <AcmeStep step={status.acme} />
    case "defaults":
      return <DefaultsStep step={status.defaults} />
    case "customer":
      return (
        <CustomerStep step={status.customer} plans={status.defaults.plans} />
      )
    case "summary":
      return <SummaryStep steps={status.steps} onOpen={onOpen} />
  }
}

/**
 * The stepper: the step list on the left, the open step on the right (title, live checks,
 * form) with Back / Skip / Next under it. The open step lives in `?step=`.
 */
export function SetupWizard({ status }: { status: SetupStatus }) {
  const t = useMessages(setupMessages)
  const errorMessage = useErrorMessage()
  const navigate = useNavigate()
  const localize = useLocalizedPath()
  const [params, setParams] = useSearchParams()
  // Frozen on open: saving a step must not jump to another one by itself.
  const [initial] = useState(() => firstOpenStep(status))
  const requested = params.get(STEP_PARAM)
  const active = isWizardKey(status, requested) ? requested : initial
  const keys = wizardKeys(status)
  const index = keys.indexOf(active)
  const step = status.steps.find((s) => s.key === active)
  const skip = useSkipStep()
  const complete = useCompleteSetup()

  function open(key: WizardKey) {
    setParams(
      (current) => {
        const next = new URLSearchParams(current)
        next.set(STEP_PARAM, key)
        return next
      },
      { replace: true }
    )
    window.scrollTo({ top: 0 })
  }

  const next = () => open(keys[Math.min(index + 1, keys.length - 1)])
  const back = () => open(keys[Math.max(index - 1, 0)])

  function skipStep() {
    if (!step) return
    skip.mutate({ step: step.key, skipped: true }, { onSuccess: next })
  }

  function finish() {
    complete.mutate(undefined, {
      onSuccess: () => {
        toast.success(t.summary.finished)
        navigate(localize("/"))
      },
    })
  }

  const text =
    active === "summary"
      ? { title: t.summary.title, description: t.summary.description }
      : t.steps[active]

  return (
    <div className="grid grid-cols-1 gap-8 lg:grid-cols-[264px_minmax(0,1fr)] lg:gap-12">
      <StepNav steps={status.steps} active={active} onSelect={open} />
      <div className="flex max-w-[760px] min-w-0 flex-col gap-8">
        <header className="flex flex-col gap-1">
          <p className="text-xm text-secondary tabular-nums">
            {t.stepOf(index + 1, keys.length)}
            {step?.optional ? ` · ${t.optional}` : ""}
          </p>
          <h2 className="text-lg font-medium text-foreground">{text.title}</h2>
          <p className="text-sm text-secondary">{text.description}</p>
        </header>

        {step?.status === "skipped" ? (
          <Callout
            icon={SkipForwardIcon}
            lead={t.skippedNote.lead}
            action={
              <Button
                variant="outline"
                size="sm"
                loading={skip.isPending}
                onClick={() => skip.mutate({ step: step.key, skipped: false })}
              >
                {t.skippedNote.undo}
              </Button>
            }
          >
            {t.skippedNote.text}
          </Callout>
        ) : null}

        <StepContent
          key={active}
          active={active}
          status={status}
          onOpen={open}
        />

        {skip.isError || complete.isError ? (
          <p className="text-sm text-error">
            {errorMessage(skip.error ?? complete.error)}
          </p>
        ) : null}

        <footer className="flex flex-wrap items-center gap-2 border-t pt-5">
          <Button variant="outline" onClick={back} disabled={index === 0}>
            {t.back}
          </Button>
          <div className="ml-auto flex items-center gap-2">
            {step?.status === "todo" ? (
              <Button
                variant="ghost"
                onClick={skipStep}
                loading={skip.isPending}
              >
                {t.skip}
              </Button>
            ) : null}
            {active === "summary" ? (
              <Button onClick={finish} loading={complete.isPending}>
                {t.summary.finish}
              </Button>
            ) : (
              <Button onClick={next}>{t.next}</Button>
            )}
          </div>
        </footer>
      </div>
    </div>
  )
}
