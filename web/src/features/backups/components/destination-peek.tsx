import { CloudIcon } from "lucide-react"
import { useState } from "react"
import { toast } from "sonner"

import { SegmentedControl } from "@/components/shared/segmented-control"
import { SidePeekForm } from "@/components/shared/side-peek"
import { Callout } from "@/components/shared/callout"
import {
  Field,
  FieldDescription,
  FieldLabel,
  FieldTitle,
} from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { Label } from "@/components/ui/label"
import { Switch } from "@/components/ui/switch"
import { useIsAdmin } from "@/features/auth"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import {
  useConnectGoogle,
  useCreateDestination,
  useGoogleStatus,
  useUpdateDestination,
} from "../hooks/use-destinations"
import { backupsMessages } from "../messages"
import type { Destination, DestinationKind, S3Input } from "../types"
import { DriveFolderField } from "./drive-folder-field"

type Props = {
  open: boolean
  onOpenChange: (open: boolean) => void
  /** Set to edit; omit to create. */
  destination?: Destination | null
  /** Path the Google consent flow comes back to (the current page). */
  returnTo: string
  /** Drive: opens the Google Picker for the destination (after closing this peek). */
  onChooseFolder?: (d: Destination) => void
  /** Drive, right after connecting: ask where backups should go. */
  chooseFolderIntro?: boolean
}

const text = (form: FormData, key: string) => String(form.get(key) ?? "").trim()

/** Create (kind select) or edit one destination in the right side peek. */
export function DestinationPeek({
  open,
  onOpenChange,
  destination,
  returnTo,
  onChooseFolder,
  chooseFolderIntro,
}: Props) {
  const editing = !!destination
  return (
    <DestinationPeekForm
      // Remount per opening so every open starts from the saved values.
      key={`${open}-${destination?.id ?? "new"}`}
      open={open}
      onOpenChange={onOpenChange}
      destination={destination}
      returnTo={returnTo}
      editing={editing}
      onChooseFolder={onChooseFolder}
      chooseFolderIntro={chooseFolderIntro}
    />
  )
}

function DestinationPeekForm({
  open,
  onOpenChange,
  destination,
  returnTo,
  editing,
  onChooseFolder,
  chooseFolderIntro,
}: Props & { editing: boolean }) {
  const t = useMessages(backupsMessages)
  const p = t.destinations.peek
  const isAdmin = useIsAdmin()
  const errorMessage = useErrorMessage()
  const google = useGoogleStatus()
  const create = useCreateDestination()
  const update = useUpdateDestination()
  const connect = useConnectGoogle()
  const [kind, setKind] = useState<DestinationKind>(
    destination?.kind ?? (isAdmin ? "local" : "s3")
  )
  const [customerAccess, setCustomerAccess] = useState(
    destination?.customer_access ?? false
  )
  const driveOff = !google.data?.configured
  const fromEnv = !!destination?.settings.from_env
  const pending = create.isPending || update.isPending || connect.isPending
  const error = [create.error, update.error, connect.error].find(Boolean)

  const kinds: { value: DestinationKind; label: string; disabled?: boolean }[] =
    [
      ...(isAdmin
        ? [{ value: "local" as const, label: t.destinations.kinds.local }]
        : []),
      { value: "s3", label: t.destinations.kinds.s3 },
      {
        value: "gdrive",
        label: t.destinations.kinds.gdrive,
        disabled: driveOff && !editing,
      },
    ]

  async function submit(form: FormData) {
    const name = text(form, "name")
    const access = isAdmin ? { customer_access: customerAccess } : {}
    const s3: S3Input = {
      endpoint: text(form, "endpoint"),
      bucket: text(form, "bucket"),
      prefix: text(form, "prefix") || undefined,
      region: text(form, "region") || undefined,
      access_key: text(form, "access_key"),
      secret_key: String(form.get("secret_key") ?? "") || undefined,
    }

    if (editing && destination) {
      await update.mutateAsync({
        id: destination.id,
        body: {
          name,
          ...access,
          ...(kind === "gdrive" ? { folder: text(form, "folder") } : {}),
          ...(kind === "local" ? { path: text(form, "path") } : {}),
          ...(kind === "s3" && !fromEnv
            ? {
                s3: {
                  ...s3,
                  // Empty keeps the stored credentials.
                  access_key: s3.access_key || undefined,
                },
              }
            : {}),
        },
      })
      toast.success(t.destinations.savedToast)
      return
    }

    if (kind === "gdrive") {
      const { url } = await connect.mutateAsync({
        name: name || undefined,
        folder: text(form, "folder") || undefined,
        ...access,
        return_to: returnTo,
      })
      window.location.assign(url)
      return
    }

    await create.mutateAsync({
      name,
      kind,
      ...access,
      ...(kind === "local" ? { path: text(form, "path") } : { s3 }),
    })
    toast.success(t.destinations.createdToast)
  }

  const submitLabel = editing
    ? p.save
    : kind === "gdrive"
      ? p.connect
      : p.submit

  return (
    <SidePeekForm
      open={open}
      onOpenChange={onOpenChange}
      icon={CloudIcon}
      title={editing ? p.editTitle : p.createTitle}
      description={p.description}
      submitLabel={submitLabel}
      isPending={pending}
      submitDisabled={!editing && kind === "gdrive" && driveOff}
      error={error ? errorMessage(error) : undefined}
      onSubmit={submit}
    >
      {editing ? null : (
        <Field>
          <FieldTitle>{p.kind}</FieldTitle>
          <SegmentedControl
            aria-label={p.kind}
            fullWidth
            value={kind}
            onValueChange={setKind}
            options={kinds}
          />
          {driveOff && !google.isPending ? (
            <FieldDescription>
              {p.googleOff}.{" "}
              {isAdmin ? p.googleOffHint : p.googleOffCustomerHint}
            </FieldDescription>
          ) : null}
        </Field>
      )}
      <Field>
        <FieldLabel htmlFor="destination-name">{p.name}</FieldLabel>
        <Input
          id="destination-name"
          name="name"
          required={kind !== "gdrive"}
          defaultValue={destination?.name ?? ""}
          autoComplete="off"
        />
      </Field>

      {kind === "local" ? (
        <Field>
          <FieldLabel htmlFor="destination-path">{p.path}</FieldLabel>
          <Input
            id="destination-path"
            name="path"
            required
            placeholder="/srv/backups"
            defaultValue={destination?.settings.path ?? ""}
            autoComplete="off"
          />
          <FieldDescription>{p.pathHint}</FieldDescription>
        </Field>
      ) : null}

      {kind === "gdrive" ? (
        <>
          {editing && destination ? (
            <DriveFolderField
              destination={destination}
              onChooseFolder={onChooseFolder}
              intro={chooseFolderIntro}
            />
          ) : (
            <Field>
              <FieldLabel htmlFor="destination-folder">{p.folder}</FieldLabel>
              <Input
                id="destination-folder"
                name="folder"
                placeholder="metrial-backups"
                defaultValue=""
                autoComplete="off"
              />
              <FieldDescription>{p.folderHint}</FieldDescription>
            </Field>
          )}
          {editing ? (
            destination?.account ? (
              <Field>
                <FieldTitle>{p.account}</FieldTitle>
                <p className="text-sm text-secondary">{destination.account}</p>
              </Field>
            ) : null
          ) : (
            <Callout icon={CloudIcon} lead={p.connect}>
              {p.connectHint}
            </Callout>
          )}
        </>
      ) : null}

      {kind === "s3" ? (
        <>
          {fromEnv ? (
            <Callout icon={CloudIcon} lead={p.fromEnv} />
          ) : (
            <>
              <Field>
                <FieldLabel htmlFor="destination-endpoint">
                  {p.endpoint}
                </FieldLabel>
                <Input
                  id="destination-endpoint"
                  name="endpoint"
                  type="url"
                  required
                  placeholder={p.endpointPlaceholder}
                  defaultValue={destination?.settings.endpoint ?? ""}
                  autoComplete="off"
                />
              </Field>
              <div className="grid grid-cols-2 gap-4">
                <Field>
                  <FieldLabel htmlFor="destination-bucket">
                    {p.bucket}
                  </FieldLabel>
                  <Input
                    id="destination-bucket"
                    name="bucket"
                    required
                    defaultValue={destination?.settings.bucket ?? ""}
                    autoComplete="off"
                  />
                </Field>
                <Field>
                  <FieldLabel htmlFor="destination-region">
                    {p.region}
                  </FieldLabel>
                  <Input
                    id="destination-region"
                    name="region"
                    placeholder="us-east-1"
                    defaultValue={destination?.settings.region ?? ""}
                    autoComplete="off"
                  />
                </Field>
              </div>
              <Field>
                <FieldLabel htmlFor="destination-prefix">{p.prefix}</FieldLabel>
                <Input
                  id="destination-prefix"
                  name="prefix"
                  defaultValue={destination?.settings.prefix ?? ""}
                  autoComplete="off"
                />
              </Field>
              <Field>
                <FieldLabel htmlFor="destination-access-key">
                  {p.accessKey}
                </FieldLabel>
                <Input
                  id="destination-access-key"
                  name="access_key"
                  required={!editing}
                  placeholder={editing ? p.secretKeep : undefined}
                  autoComplete="off"
                />
              </Field>
              <Field>
                <FieldLabel htmlFor="destination-secret-key">
                  {p.secretKey}
                </FieldLabel>
                <Input
                  id="destination-secret-key"
                  name="secret_key"
                  type="password"
                  required={!editing}
                  placeholder={editing ? p.secretKeep : undefined}
                  autoComplete="new-password"
                />
              </Field>
            </>
          )}
        </>
      ) : null}

      {isAdmin && !destination?.builtin ? (
        <Field
          orientation="horizontal"
          className="items-center justify-between"
        >
          <div className="flex min-w-0 flex-col">
            <Label htmlFor="destination-customer-access">
              {p.customerAccess}
            </Label>
            <FieldDescription>{p.customerAccessHint}</FieldDescription>
          </div>
          <Switch
            id="destination-customer-access"
            checked={customerAccess}
            onCheckedChange={setCustomerAccess}
          />
        </Field>
      ) : null}
    </SidePeekForm>
  )
}
