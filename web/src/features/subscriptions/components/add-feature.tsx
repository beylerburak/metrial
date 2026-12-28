import {
  ArchiveIcon,
  ClockIcon,
  CodeXmlIcon,
  DatabaseIcon,
  MailIcon,
  PlusIcon,
  TerminalIcon,
  type LucideIcon,
} from "lucide-react"
import { useId, useState } from "react"

import { Button } from "@/components/ui/button"
import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from "@/components/ui/popover"
import { Switch } from "@/components/ui/switch"
import { useMessages } from "@/i18n"

import { useUpdateFeatures } from "../hooks/use-update-features"
import { subscriptionsMessages } from "../messages"
import type { FeatureKey, ProjectFeature, SubscriptionDetail } from "../types"

const ICONS: Record<FeatureKey, LucideIcon> = {
  php: CodeXmlIcon,
  databases: DatabaseIcon,
  mail: MailIcon,
  cron: ClockIcon,
  terminal: TerminalIcon,
  backups: ArchiveIcon,
}

/**
 * "Add Feature" after an own project's tabs: which optional parts have a tab. It only shows and
 * hides tabs; a feature in use can't be hidden.
 */
export function AddFeature({
  project,
  onAdded,
  onRemoved,
}: {
  project: SubscriptionDetail
  onAdded: (key: FeatureKey) => void
  onRemoved: (key: FeatureKey) => void
}) {
  const t = useMessages(subscriptionsMessages).features
  const [open, setOpen] = useState(false)
  const update = useUpdateFeatures(project.id)

  function toggle(feature: ProjectFeature, on: boolean) {
    const keys = project.features
      .filter((f) => (f.key === feature.key ? on : f.shown))
      .map((f) => f.key)
    update.mutate(keys, {
      onSuccess: () => {
        if (!on) return onRemoved(feature.key)
        setOpen(false)
        onAdded(feature.key)
      },
    })
  }

  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <Button
          variant="outline"
          size="sm"
          className="shrink-0"
          aria-label={t.add}
        >
          <PlusIcon />
          <span className="hidden sm:inline">{t.add}</span>
        </Button>
      </PopoverTrigger>
      <PopoverContent
        align="end"
        className="w-[min(24rem,calc(100vw-2rem))] gap-1 p-2"
      >
        <p className="px-2 pt-1 pb-1 text-[13px] leading-[18px] text-secondary">
          {t.hint}
        </p>
        {project.features.map((feature) => (
          <FeatureRow
            key={feature.key}
            feature={feature}
            disabled={update.isPending}
            onChange={(on) => toggle(feature, on)}
          />
        ))}
      </PopoverContent>
    </Popover>
  )
}

function FeatureRow({
  feature,
  disabled,
  onChange,
}: {
  feature: ProjectFeature
  disabled: boolean
  onChange: (on: boolean) => void
}) {
  const t = useMessages(subscriptionsMessages).features
  const id = useId()
  const Icon = ICONS[feature.key]
  const { name, description } = t.items[feature.key]
  return (
    <label
      htmlFor={id}
      className="flex cursor-pointer items-center gap-3 rounded-lg p-2 transition-colors hover:bg-gray-alpha-50 has-disabled:cursor-default has-disabled:hover:bg-transparent"
    >
      <Icon
        aria-hidden
        className="size-[18px] shrink-0 self-start text-secondary"
        strokeWidth={1.5}
      />
      <span className="flex min-w-0 flex-1 flex-col gap-0.5">
        <span className="text-sm leading-[18px] font-medium">{name}</span>
        <span className="text-[13px] leading-[18px] text-secondary">
          {feature.in_use ? t.inUse : description}
        </span>
      </span>
      <Switch
        id={id}
        checked={feature.shown}
        disabled={disabled || feature.in_use}
        onCheckedChange={onChange}
      />
    </label>
  )
}
