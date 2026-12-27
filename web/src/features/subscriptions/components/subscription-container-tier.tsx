import { CircleAlertIcon, ShieldAlertIcon } from "lucide-react"
import { useState } from "react"

import { Callout } from "@/components/shared/callout"
import { SectionCard } from "@/components/shared/section-card"
import { SettingsRow } from "@/components/shared/settings-rows"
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
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"
import { Spinner } from "@/components/ui/spinner"
import { useIsAdmin, useIsOperator } from "@/features/auth"
import {
  TierBadge,
  containerTiersMessages,
  isTier,
} from "@/features/container-tiers"
import { usePlans } from "@/features/plans"
import { commonMessages, useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { useTrustedLeftovers } from "../hooks/use-trusted-leftovers"
import { useUpdateContainerTier } from "../hooks/use-update-container-tier"
import { subscriptionsMessages } from "../messages"
import type { ContainerTierChoice, Subscription } from "../types"

/** Overview setting: the subscription's container tier; admins change it in a dialog. */
export function SubscriptionContainerTier({
  subscription: s,
}: {
  subscription: Subscription
}) {
  const { containerTier: t } = useMessages(subscriptionsMessages)
  const tiers = useMessages(containerTiersMessages)
  const isOperator = useIsOperator()
  const [editing, setEditing] = useState(false)
  const effective = s.container_tier_effective
  const label = isTier(effective) ? tiers.tiers[effective] : effective

  return (
    <SectionCard
      title={t.section}
      description={t.sectionDescription}
      as="div"
      variant="flat"
    >
      <SettingsRow
        title={
          <span className="inline-flex items-center gap-2">
            {t.title}
            <TierBadge tier={effective} />
          </span>
        }
        description={
          s.container_tier
            ? t.own(label)
            : s.plan_id === null
              ? t.byDefault(label)
              : t.fromPlan(label)
        }
        action={
          isOperator ? (
            <Button variant="outline" onClick={() => setEditing(true)}>
              {t.change}
            </Button>
          ) : undefined
        }
      />
      {isOperator ? (
        <Dialog open={editing} onOpenChange={setEditing}>
          {editing ? (
            <TierForm subscription={s} onClose={() => setEditing(false)} />
          ) : null}
        </Dialog>
      ) : null}
    </SectionCard>
  )
}

function TierForm({
  subscription: s,
  onClose,
}: {
  subscription: Subscription
  onClose: () => void
}) {
  const { containerTier: t } = useMessages(subscriptionsMessages)
  const tiers = useMessages(containerTiersMessages)
  const common = useMessages(commonMessages)
  const errorMessage = useErrorMessage()
  const isAdmin = useIsAdmin()
  const mutation = useUpdateContainerTier()
  const plans = usePlans()
  const [choice, setChoice] = useState<ContainerTierChoice>(
    isTier(s.container_tier) ? s.container_tier : "plan"
  )
  const hasPlan = s.plan_id !== null
  // Without an own tier the effective one is the plan's; otherwise look the plan up. Without a
  // plan the default is `standard`.
  const planTier = !s.container_tier
    ? s.container_tier_effective
    : hasPlan
      ? plans.data?.find((p) => p.id === s.plan_id)?.container_tier
      : "standard"
  const hasCustomer = s.customer_id !== null
  // Becoming trusted is confirmed against what stays in place.
  const becomesTrusted =
    s.container_tier_effective !== "trusted" && choice === "trusted"
  const leftovers = useTrustedLeftovers(s.id, becomesTrusted)
  const failure = mutation.error ?? (becomesTrusted ? leftovers.error : null)
  const error = failure ? errorMessage(failure) : null

  return (
    <DialogContent className="sm:max-w-lg">
      <form
        className="flex flex-col gap-5"
        onSubmit={(event) => {
          event.preventDefault()
          mutation.mutate(
            { id: s.id, tier: choice, confirm: becomesTrusted },
            { onSuccess: onClose }
          )
        }}
      >
        <DialogHeader>
          <DialogTitle>{t.dialogTitle}</DialogTitle>
          <DialogDescription>
            {hasPlan ? t.dialogDescription : t.dialogDescriptionNoPlan}
          </DialogDescription>
        </DialogHeader>
        <Field>
          <FieldLabel htmlFor="subscription-container-tier">
            {t.title}
          </FieldLabel>
          <Select
            value={choice}
            onValueChange={(v) => {
              setChoice(v as ContainerTierChoice)
              mutation.reset()
            }}
            disabled={mutation.isPending}
          >
            <SelectTrigger id="subscription-container-tier">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value="plan">
                {!isTier(planTier)
                  ? t.planDefaultUnknown
                  : hasPlan
                    ? t.planDefault(tiers.tiers[planTier])
                    : t.noPlanDefault(tiers.tiers[planTier])}
              </SelectItem>
              <SelectItem value="standard">{tiers.tiers.standard}</SelectItem>
              <SelectItem value="extended">{tiers.tiers.extended}</SelectItem>
              {/* The trusted tier is for full admins only (kept while already set). */}
              {isAdmin || choice === "trusted" ? (
                <SelectItem value="trusted" disabled={hasCustomer}>
                  {tiers.tiers.trusted}
                </SelectItem>
              ) : null}
            </SelectContent>
          </Select>
          <FieldDescription>
            {choice === "plan"
              ? isTier(planTier)
                ? tiers.hints[planTier]
                : null
              : tiers.hints[choice]}
          </FieldDescription>
          {hasCustomer && (isAdmin || choice === "trusted") ? (
            <FieldDescription>{t.trustedNeedsPlatform}</FieldDescription>
          ) : null}
        </Field>
        {choice === "trusted" ? (
          <Callout
            variant="warning"
            icon={ShieldAlertIcon}
            lead={t.trustedWarningLead}
          >
            {t.trustedWarning}
          </Callout>
        ) : null}
        {becomesTrusted && leftovers.data ? (
          <Field>
            <FieldLabel>{t.leftoversTitle}</FieldLabel>
            <FieldDescription>
              {leftovers.data.remaining.length
                ? t.leftoversHint
                : t.leftoversNone}
            </FieldDescription>
            {leftovers.data.remaining.length ? (
              <ul className="max-h-48 space-y-2 overflow-y-auto text-sm">
                {leftovers.data.remaining.map((left) => (
                  <li key={left.kind}>
                    <span className="font-medium">
                      {t.leftoverKinds[left.kind]}
                    </span>
                    <ul className="break-all text-secondary">
                      {left.items.map((item, index) => (
                        <li key={index}>{item}</li>
                      ))}
                    </ul>
                  </li>
                ))}
              </ul>
            ) : null}
          </Field>
        ) : null}
        {error ? (
          <Alert variant="destructive">
            <CircleAlertIcon />
            <AlertDescription>{error}</AlertDescription>
          </Alert>
        ) : null}
        <DialogFooter>
          <Button
            type="button"
            variant="outline"
            disabled={mutation.isPending}
            onClick={onClose}
          >
            {common.cancel}
          </Button>
          <Button
            type="submit"
            disabled={
              mutation.isPending || (becomesTrusted && !leftovers.isSuccess)
            }
          >
            {mutation.isPending ? <Spinner /> : null}
            {t.submit}
          </Button>
        </DialogFooter>
      </form>
    </DialogContent>
  )
}
