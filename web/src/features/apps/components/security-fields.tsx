import { CircleAlertIcon } from "lucide-react"

import { FormSection } from "@/components/shared/form-section"
import { Alert, AlertDescription } from "@/components/ui/alert"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import {
  EXTENDED_CAPS,
  STANDARD_CAPS,
  TierBadge,
  containerTiersMessages,
  isTier,
  requiredTier,
  tierAllows,
} from "@/features/container-tiers"
import { useMessages } from "@/i18n"

import { formCapAdd, formDevices } from "../lib/container-security"
import { appsMessages } from "../messages"
import type { App } from "../types"
import type { ContainerForm } from "./container-fields"
import { Toggle } from "./toggle"

/** Capabilities, devices and unmask of a container, with the tier they need vs the ceiling. */
export function SecurityFields({
  app,
  value,
  onChange,
}: {
  app: App
  value: ContainerForm
  onChange: (value: ContainerForm) => void
}) {
  const p = useMessages(appsMessages).peek
  const tiers = useMessages(containerTiersMessages)
  const set = (patch: Partial<ContainerForm>) =>
    onChange({ ...value, ...patch })
  const need = requiredTier({
    capAdd: formCapAdd(value),
    devices: formDevices(value),
    unmask: value.unmask,
  })
  const ceiling = app.container_tier
  const exceeds = isTier(ceiling) && !tierAllows(ceiling, need)
  const label = (x: string) => (isTier(x) ? tiers.tiers[x] : x)

  return (
    <FormSection
      title={p.securitySection.title}
      description={p.securitySection.description}
    >
      <div className="flex flex-wrap items-center gap-x-6 gap-y-2 text-sm">
        <span className="inline-flex items-center gap-2">
          <span className="text-secondary">{p.tierNeeded}</span>
          <TierBadge tier={need} />
        </span>
        <span className="inline-flex items-center gap-2">
          <span className="text-secondary">{p.tierCeiling}</span>
          <TierBadge tier={ceiling} />
        </span>
      </div>
      {exceeds ? (
        <Alert variant="warning">
          <CircleAlertIcon />
          <AlertDescription>
            {tiers.exceeds(label(need), label(ceiling))}
          </AlertDescription>
        </Alert>
      ) : null}
      <Field>
        <FieldLabel htmlFor="app-container-cap-add">{p.capAdd}</FieldLabel>
        <Input
          id="app-container-cap-add"
          value={value.capAdd}
          onChange={(e) => set({ capAdd: e.target.value })}
          onBlur={() => set({ capAdd: formCapAdd(value).join(", ") })}
          className="font-mono"
          placeholder="NET_ADMIN, SYS_ADMIN"
          autoComplete="off"
          spellCheck={false}
        />
        <FieldDescription>
          {p.capAddHint(STANDARD_CAPS.join(", "), EXTENDED_CAPS.join(", "))}
        </FieldDescription>
      </Field>
      <Field>
        <FieldLabel htmlFor="app-container-devices">{p.devices}</FieldLabel>
        <Input
          id="app-container-devices"
          value={value.devices}
          onChange={(e) => set({ devices: e.target.value })}
          onBlur={() => set({ devices: formDevices(value).join(", ") })}
          className="font-mono"
          placeholder="/dev/net/tun, /dev/fuse"
          autoComplete="off"
          spellCheck={false}
        />
        <FieldDescription>{p.devicesHint}</FieldDescription>
      </Field>
      <Toggle
        id="app-container-unmask"
        label={p.unmask}
        hint={p.unmaskHint}
        checked={value.unmask}
        onCheckedChange={(unmask) => set({ unmask })}
      />
    </FormSection>
  )
}
