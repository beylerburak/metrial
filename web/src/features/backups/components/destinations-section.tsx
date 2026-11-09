import {
  CloudIcon,
  FolderOpenIcon,
  HardDriveIcon,
  PencilIcon,
  PlugZapIcon,
  PlusIcon,
  RefreshCwIcon,
  Trash2Icon,
} from "lucide-react"
import { useEffect, useRef, useState } from "react"
import { useLocation, useNavigate, useSearchParams } from "react-router"
import { useQueryClient } from "@tanstack/react-query"
import { toast } from "sonner"

import { ConfirmDialog } from "@/components/shared/confirm-dialog"
import {
  DataView,
  MutedCell,
  PrimaryCell,
  type DataViewColumn,
} from "@/components/shared/data-view"
import { RowActionsMenu } from "@/components/shared/row-actions-menu"
import { SectionCard } from "@/components/shared/section-card"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip"
import { useIsAdmin } from "@/features/auth"
import { useMessages } from "@/i18n"
import { ApiError } from "@/lib/api-client"
import { useErrorMessage } from "@/lib/use-error-message"

import { getGoogleStatus } from "../api"
import { useChooseDriveFolder } from "../hooks/use-drive-folder"
import {
  destinationsQueryKey,
  useCompleteOauth,
  useConnectGoogle,
  useDestinations,
  useGoogleStatus,
  useRemoveDestination,
  useTestDestination,
} from "../hooks/use-destinations"
import { backupsMessages } from "../messages"
import type { Destination } from "../types"
import { DestinationPeek } from "./destination-peek"

const STATUS_VARIANT = {
  ok: "success",
  needs_reconnect: "warning",
  error: "destructive",
} as const

/**
 * Backup destinations: table, create/edit peek and the Google Drive return leg. Admins see all
 * destinations; customers their own plus the admin ones shared with them (read-only).
 */
export function DestinationsSection({
  returnSearch = "",
}: {
  /** Query (without `?`) restored after the OAuth return, e.g. `tab=backups`. */
  returnSearch?: string
}) {
  const t = useMessages(backupsMessages)
  const p = t.destinations
  const isAdmin = useIsAdmin()
  const errorMessage = useErrorMessage()
  const location = useLocation()
  const navigate = useNavigate()
  const [search] = useSearchParams()
  const query = useDestinations()
  const test = useTestDestination()
  const remove = useRemoveDestination()
  const connect = useConnectGoogle()
  const complete = useCompleteOauth()
  const google = useGoogleStatus()
  const choose = useChooseDriveFolder()
  const client = useQueryClient()
  const [peek, setPeek] = useState<{
    destination: Destination | null
    /** Right after a Drive connection: ask where backups should go. */
    intro?: boolean
  } | null>(null)
  const [removing, setRemoving] = useState<Destination | null>(null)
  const [testingId, setTestingId] = useState<number | null>(null)

  // Back from Google: `?oauth=<state>` is completed exactly once, then dropped from the URL.
  const oauth = search.get("oauth")
  const completed = useRef<string | null>(null)
  useEffect(() => {
    if (!oauth || completed.current === oauth) return
    completed.current = oauth
    complete.mutate(oauth, {
      onSuccess: async (destination) => {
        toast.success(p.connectedToast(destination.name))
        // Offer the folder step when a folder can be picked and none is set yet.
        const status = await client
          .fetchQuery({
            queryKey: [...destinationsQueryKey, "google"],
            queryFn: getGoogleStatus,
          })
          .catch(() => null)
        if (status?.picker && !destination.folder_id && destination.editable) {
          setPeek({ destination, intro: true })
        }
      },
      onError: (e) => toast.error(`${p.connectFailed}: ${errorMessage(e)}`),
      onSettled: () =>
        void navigate(
          `${location.pathname}${returnSearch ? `?${returnSearch}` : ""}`,
          { replace: true }
        ),
    })
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [oauth])

  // The Picker can't be used behind the (modal) peek: close it, then open the Picker.
  const chooseFolder = (d: Destination) => {
    setPeek(null)
    choose.mutate(d, {
      onSuccess: (saved) => saved && toast.success(p.peek.folderSavedToast),
      onError: (e) =>
        toast.error(
          e instanceof ApiError
            ? errorMessage(e)
            : `${p.peek.pickerFailed}: ${e.message}`
        ),
    })
  }

  const reconnect = (d: Destination) =>
    connect.mutate(
      {
        destination_id: d.id,
        name: d.name,
        folder: d.folder ?? undefined,
        return_to: location.pathname,
      },
      {
        onSuccess: ({ url }) => window.location.assign(url),
        onError: (e) => toast.error(errorMessage(e)),
      }
    )

  const owner = (d: Destination) =>
    d.builtin
      ? p.builtin
      : d.customer_id === null
        ? isAdmin
          ? p.owner.admin
          : p.owner.shared
        : p.owner.customer

  const columns: DataViewColumn<Destination>[] = [
    {
      id: "name",
      header: p.columns.name,
      width: "minmax(12rem,2fr)",
      hideable: false,
      sortValue: (d) => d.name,
      cell: (d) => (
        <PrimaryCell
          icon={d.kind === "gdrive" ? CloudIcon : HardDriveIcon}
          title={d.name}
          subtitle={d.editable ? undefined : p.readOnly}
        />
      ),
    },
    {
      id: "kind",
      header: p.columns.kind,
      width: "max-content",
      hideBelow: "sm",
      sortValue: (d) => d.kind,
      cell: (d) => <MutedCell>{p.kinds[d.kind]}</MutedCell>,
    },
    {
      id: "owner",
      header: p.columns.owner,
      width: "max-content",
      hideBelow: "md",
      sortValue: (d) => owner(d),
      cell: (d) => <MutedCell>{owner(d)}</MutedCell>,
    },
    {
      id: "status",
      header: p.columns.status,
      width: "max-content",
      sortValue: (d) => d.status,
      cell: (d) => {
        const badge = (
          <Badge size="sm" variant={STATUS_VARIANT[d.status]}>
            {p.status[d.status]}
          </Badge>
        )
        if (!d.status_message || d.status === "ok") return badge
        return (
          <Tooltip>
            <TooltipTrigger asChild>
              <span className="inline-flex">{badge}</span>
            </TooltipTrigger>
            <TooltipContent>{d.status_message}</TooltipContent>
          </Tooltip>
        )
      },
    },
    {
      id: "account",
      header: p.columns.account,
      width: "minmax(8rem,1fr)",
      hideBelow: "lg",
      sortValue: (d) => d.account ?? "",
      cell: (d) => <MutedCell mono>{d.account ?? "—"}</MutedCell>,
    },
  ]

  const actions = (d: Destination) => {
    const mutable = d.editable && !d.builtin
    return [
      {
        label: p.test,
        icon: PlugZapIcon,
        disabled: testingId === d.id,
        onSelect: () => {
          setTestingId(d.id)
          test.mutate(d.id, {
            onSuccess: (r) =>
              r.ok
                ? toast.success(p.testOk(r.message))
                : toast.error(r.message || p.testFailed),
            onError: (e) => toast.error(errorMessage(e)),
            onSettled: () => setTestingId(null),
          })
        },
      },
      ...(d.kind === "gdrive" && d.status === "needs_reconnect" && d.editable
        ? [
            {
              label: p.reconnect,
              icon: RefreshCwIcon,
              onSelect: () => reconnect(d),
            },
          ]
        : []),
      ...(d.kind === "gdrive" && d.editable && google.data?.picker
        ? [
            {
              label: p.peek.chooseFolder,
              icon: FolderOpenIcon,
              disabled: choose.isPending || d.status === "needs_reconnect",
              onSelect: () => chooseFolder(d),
            },
          ]
        : []),
      ...(mutable
        ? [
            {
              label: p.edit,
              icon: PencilIcon,
              onSelect: () => setPeek({ destination: d }),
            },
            {
              label: p.remove,
              icon: Trash2Icon,
              destructive: true,
              onSelect: () => {
                remove.reset()
                setRemoving(d)
              },
            },
          ]
        : []),
    ]
  }

  const addButton = (
    <Button onClick={() => setPeek({ destination: null })}>
      <PlusIcon />
      {p.add}
    </Button>
  )

  return (
    <SectionCard
      as="div"
      bare
      title={p.title}
      description={p.description}
      actions={addButton}
    >
      <DataView
        id="backup-destinations"
        urlPrefix="dest"
        query={query}
        columns={columns}
        toolbar={false}
        pageSize={0}
        getRowId={(d) => d.id}
        rowLabel={(d) => d.name}
        empty={{
          icon: <CloudIcon />,
          title: p.empty.title,
          description: p.empty.description,
          action: addButton,
        }}
        rowActions={(d) => (
          <>
            {d.kind === "gdrive" &&
            d.status === "needs_reconnect" &&
            d.editable ? (
              <Button
                variant="outline"
                size="sm"
                disabled={connect.isPending}
                onClick={() => reconnect(d)}
              >
                <RefreshCwIcon />
                {p.reconnect}
              </Button>
            ) : null}
            <RowActionsMenu label={p.actionsFor(d.name)} actions={actions(d)} />
          </>
        )}
      />
      <DestinationPeek
        open={!!peek}
        onOpenChange={(open) => !open && setPeek(null)}
        destination={peek?.destination}
        returnTo={location.pathname}
        onChooseFolder={chooseFolder}
        chooseFolderIntro={peek?.intro}
      />
      <ConfirmDialog
        open={!!removing}
        onOpenChange={(open) => !open && setRemoving(null)}
        title={p.removeDialog.title(removing?.name ?? "")}
        description={p.removeDialog.description}
        submitLabel={p.removeDialog.submit}
        destructive
        isPending={remove.isPending}
        error={remove.error ? errorMessage(remove.error) : null}
        onConfirm={() =>
          removing &&
          remove.mutate(removing.id, {
            onSuccess: () => {
              setRemoving(null)
              toast.success(p.removedToast)
            },
          })
        }
      />
    </SectionCard>
  )
}
