import {
  DatabaseZapIcon,
  DownloadIcon,
  Loader2Icon,
  KeyRoundIcon,
  PuzzleIcon,
  Trash2Icon,
  UploadIcon,
} from "lucide-react"
import { useState } from "react"

import {
  RowActionsMenu,
  type RowAction,
} from "@/components/shared/row-actions-menu"
import { useMessages } from "@/i18n"

import { databaseExportUrl } from "../api"
import { useAdminerAvailable, useOpenInAdminer } from "../hooks/use-adminer"
import { databasesMessages } from "../messages"
import type { Database, DatabaseCredentials } from "../types"
import { ChangePasswordDialog } from "./change-password-dialog"
import { CredentialsDialog } from "./credentials-dialog"
import { DeleteDatabaseDialog } from "./delete-database-dialog"
import { ExtensionsDialog } from "./extensions-dialog"
import { ImportDatabaseDialog } from "./import-database-dialog"

type Open = "password" | "import" | "extensions" | "delete" | null

/** "More" menu of one database row: web UI, export, import, extensions (PostgreSQL),
 * password, delete. */
export function DatabaseActions({ database }: { database: Database }) {
  const t = useMessages(databasesMessages)
  const [open, setOpen] = useState<Open>(null)
  const [credentials, setCredentials] = useState<DatabaseCredentials | null>(
    null
  )
  const adminer = useOpenInAdminer(database)
  const adminerAvailable = useAdminerAvailable(database.engine)
  const toggle = (which: Exclude<Open, null>) => (next: boolean) =>
    setOpen(next ? which : null)

  const items: RowAction[] = [
    ...(adminerAvailable
      ? [
          {
            label:
              database.engine === "mysql"
                ? t.adminer.open.phpmyadmin
                : t.adminer.open.pgweb,
            icon: adminer.isPending ? Loader2Icon : DatabaseZapIcon,
            disabled: adminer.isPending,
            onSelect: adminer.open,
          },
        ]
      : []),
    {
      label: t.actions.export,
      icon: DownloadIcon,
      onSelect: () => {
        const link = document.createElement("a")
        link.href = databaseExportUrl(database.id)
        link.download = ""
        link.click()
      },
    },
    {
      label: t.actions.import,
      icon: UploadIcon,
      onSelect: () => setOpen("import"),
    },
    ...(database.engine === "postgres"
      ? [
          {
            label: t.extensions.menu,
            icon: PuzzleIcon,
            onSelect: () => setOpen("extensions"),
          },
        ]
      : []),
    {
      label: t.actions.password,
      icon: KeyRoundIcon,
      onSelect: () => setOpen("password"),
    },
    {
      label: t.actions.delete,
      icon: Trash2Icon,
      destructive: true,
      onSelect: () => setOpen("delete"),
    },
  ]

  return (
    <>
      <RowActionsMenu actions={items} label={t.actions.menu(database.name)} />
      <ChangePasswordDialog
        database={database}
        open={open === "password"}
        onOpenChange={toggle("password")}
        onChanged={setCredentials}
      />
      <ImportDatabaseDialog
        database={database}
        open={open === "import"}
        onOpenChange={toggle("import")}
      />
      {database.engine === "postgres" ? (
        <ExtensionsDialog
          database={database}
          open={open === "extensions"}
          onOpenChange={toggle("extensions")}
        />
      ) : null}
      <DeleteDatabaseDialog
        database={database}
        open={open === "delete"}
        onOpenChange={toggle("delete")}
      />
      <CredentialsDialog
        credentials={credentials}
        onClose={() => setCredentials(null)}
      />
    </>
  )
}
