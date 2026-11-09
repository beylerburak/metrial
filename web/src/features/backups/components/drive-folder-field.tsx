import { FolderOpenIcon, HardDriveIcon, InfoIcon } from "lucide-react"
import { toast } from "sonner"

import { Callout } from "@/components/shared/callout"
import { Button } from "@/components/ui/button"
import {
  Field,
  FieldDescription,
  FieldLabel,
  FieldTitle,
} from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import {
  useDestinations,
  useGoogleStatus,
  useUpdateDestination,
} from "../hooks/use-destinations"
import { backupsMessages } from "../messages"
import type { Destination } from "../types"

/**
 * Where a Drive destination writes (edit peek): the picked parent folder (or My Drive), the
 * subfolder below it, "Choose folder" (Google Picker, opened by the caller once the peek is
 * closed) and "Use My Drive".
 */
export function DriveFolderField({
  destination,
  onChooseFolder,
  intro,
}: {
  destination: Destination
  /** Opens the Google Picker; the caller closes the peek first. */
  onChooseFolder?: (d: Destination) => void
  /** Right after connecting: ask where backups should go. */
  intro?: boolean
}) {
  const t = useMessages(backupsMessages)
  const p = t.destinations.peek
  const errorMessage = useErrorMessage()
  const google = useGoogleStatus()
  const destinations = useDestinations()
  const update = useUpdateDestination()
  // The peek holds a snapshot; the folder may change while it is open ("Use My Drive").
  const live =
    destinations.data?.find((d) => d.id === destination.id) ?? destination
  const picker = !!google.data?.picker && !!onChooseFolder
  const parent = live.folder_name || p.myDrive
  const path = live.folder ? `${parent}/${live.folder}` : parent

  const resetToMyDrive = () =>
    update.mutate(
      { id: live.id, body: { folder_id: "" } },
      {
        onSuccess: () => toast.success(p.folderSavedToast),
        onError: (e) => toast.error(errorMessage(e)),
      }
    )

  return (
    <>
      {intro ? (
        <Callout icon={FolderOpenIcon} lead={p.chooseFirst}>
          {p.chooseFirstHint}
        </Callout>
      ) : null}
      <Field>
        <FieldTitle>{p.location}</FieldTitle>
        <div className="flex flex-wrap items-center gap-2">
          <span className="mr-auto flex min-w-0 items-center gap-2 text-sm">
            <HardDriveIcon
              aria-hidden
              strokeWidth={1.5}
              className="size-[18px] shrink-0 text-secondary"
            />
            <span className="truncate">{path}</span>
          </span>
          {live.folder_id ? (
            <Button
              type="button"
              variant="outline"
              size="sm"
              disabled={update.isPending}
              onClick={resetToMyDrive}
            >
              {p.useMyDrive}
            </Button>
          ) : null}
          {picker ? (
            <Button
              type="button"
              variant="outline"
              size="sm"
              onClick={() => onChooseFolder?.(live)}
            >
              <FolderOpenIcon />
              {p.chooseFolder}
            </Button>
          ) : null}
        </div>
        {!google.isPending && !google.data?.picker ? (
          <FieldDescription>{p.pickerOff}</FieldDescription>
        ) : null}
      </Field>
      <Field>
        <FieldLabel htmlFor="destination-folder">{p.subfolder}</FieldLabel>
        <Input
          id="destination-folder"
          name="folder"
          placeholder="metrial-backups"
          defaultValue={destination.folder ?? ""}
          autoComplete="off"
        />
        <FieldDescription>{p.subfolderHint}</FieldDescription>
      </Field>
      <Callout icon={InfoIcon} lead={p.folderNote} />
    </>
  )
}
