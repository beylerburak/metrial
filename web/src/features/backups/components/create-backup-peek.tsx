import { useQuery } from "@tanstack/react-query"
import { ArchiveIcon } from "lucide-react"
import { useState } from "react"

import { SegmentedControl } from "@/components/shared/segmented-control"
import { SidePeekForm } from "@/components/shared/side-peek"
import { Checkbox } from "@/components/ui/checkbox"
import {
  Field,
  FieldDescription,
  FieldLabel,
  FieldTitle,
} from "@/components/ui/field"
import { Label } from "@/components/ui/label"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { getSchedule } from "../api"
import { useCreateBackup, useSubscriptionOptions } from "../hooks/use-backups"
import { backupsMessages } from "../messages"
import type { BackupContent, BackupMode } from "../types"
import { DestinationSelect } from "./destination-select"

type Props = {
  open: boolean
  onOpenChange: (open: boolean) => void
  /** Fixed subscription (its own Backups tab); otherwise the user picks one. */
  subscriptionId?: number
  onCreated: () => void
}

const ALL: BackupContent = { files: true, databases: true, mail: true }

/** Create now: destination, type and contents default to the subscription's schedule. */
export function CreateBackupPeek({
  open,
  onOpenChange,
  subscriptionId,
  onCreated,
}: Props) {
  const t = useMessages(backupsMessages)
  const p = t.createPeek
  const errorMessage = useErrorMessage()
  const subscriptions = useSubscriptionOptions()
  const create = useCreateBackup()
  const [picked, setPicked] = useState("")
  const subscription = subscriptionId ?? (picked ? Number(picked) : undefined)
  const schedule = useQuery({
    queryKey: ["backup-schedule", subscription ?? 0],
    queryFn: () => getSchedule(subscription ?? 0),
    enabled: open,
  })
  // Explicit choices; until then the schedule's values.
  const [destination, setDestination] = useState<number | null | undefined>()
  const [mode, setMode] = useState<BackupMode | undefined>()
  const [content, setContent] = useState<BackupContent | undefined>()
  const effective = {
    destination: destination ?? schedule.data?.destination_id ?? null,
    mode: mode ?? schedule.data?.mode ?? "incremental",
    content: content ?? schedule.data?.content ?? ALL,
  }
  const noContent = !Object.values(effective.content).some(Boolean)

  return (
    <SidePeekForm
      open={open}
      onOpenChange={(next) => {
        if (next) {
          create.reset()
          setPicked("")
          setDestination(undefined)
          setMode(undefined)
          setContent(undefined)
        }
        onOpenChange(next)
      }}
      icon={ArchiveIcon}
      title={p.title}
      description={p.description}
      submitLabel={p.submit}
      isPending={create.isPending}
      submitDisabled={!subscription || noContent}
      error={create.error ? errorMessage(create.error) : undefined}
      onSubmit={async () => {
        if (!subscription) return
        await create.mutateAsync({
          subscription_id: subscription,
          destination_id: effective.destination ?? undefined,
          mode: effective.mode,
          content: effective.content,
        })
        onCreated()
      }}
    >
      {subscriptionId ? null : (
        <Field>
          <FieldLabel htmlFor="backup-subscription">
            {p.subscription}
          </FieldLabel>
          <Select
            value={picked}
            onValueChange={(v) => {
              setPicked(v)
              setDestination(undefined)
              setMode(undefined)
              setContent(undefined)
            }}
            required
          >
            <SelectTrigger id="backup-subscription">
              <SelectValue placeholder={p.subscriptionPlaceholder} />
            </SelectTrigger>
            <SelectContent>
              {subscriptions.data?.map((s) => (
                <SelectItem key={s.id} value={String(s.id)}>
                  {s.domain}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </Field>
      )}
      <Field>
        <FieldLabel htmlFor="backup-destination">{p.destination}</FieldLabel>
        <DestinationSelect
          id="backup-destination"
          value={effective.destination}
          onChange={setDestination}
        />
      </Field>
      <Field>
        <FieldTitle>{p.mode}</FieldTitle>
        <SegmentedControl
          aria-label={p.mode}
          fullWidth
          value={effective.mode}
          onValueChange={setMode}
          options={[
            { value: "incremental", label: t.mode.incremental },
            { value: "archive", label: t.mode.archive },
          ]}
        />
        <FieldDescription>
          {effective.mode === "incremental"
            ? t.mode.incrementalHint
            : t.mode.archiveHint}
        </FieldDescription>
      </Field>
      <Field>
        <FieldTitle>{p.content}</FieldTitle>
        <div className="flex flex-wrap gap-x-5 gap-y-2">
          {(["files", "databases", "mail"] as const).map((key) => (
            <div key={key} className="flex items-center gap-2">
              <Checkbox
                id={`backup-content-${key}`}
                checked={effective.content[key]}
                onCheckedChange={(v) =>
                  setContent({ ...effective.content, [key]: v === true })
                }
              />
              <Label htmlFor={`backup-content-${key}`}>
                {t.contentLabels[key]}
              </Label>
            </div>
          ))}
        </div>
      </Field>
    </SidePeekForm>
  )
}
