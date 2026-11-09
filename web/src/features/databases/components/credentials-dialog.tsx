import { KeyRoundIcon } from "lucide-react"

import { Callout } from "@/components/shared/callout"
import { CopyButton } from "@/components/shared/copy-button"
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
import {
  InputGroup,
  InputGroupAddon,
  InputGroupInput,
} from "@/components/ui/input-group"
import { useMessages } from "@/i18n"

import { databasesMessages } from "../messages"
import type { DatabaseCredentials } from "../types"

type CredentialsDialogProps = {
  /** `null` closes the dialog. */
  credentials: DatabaseCredentials | null
  onClose: () => void
}

/** "Created" dialog (token created): read-only mono values with copy buttons. */
export function CredentialsDialog({
  credentials,
  onClose,
}: CredentialsDialogProps) {
  const t = useMessages(databasesMessages)
  const c = t.credentials
  const rows = credentials
    ? [
        { id: "name", label: c.database, value: credentials.name },
        { id: "user", label: c.user, value: credentials.user },
        { id: "password", label: c.password, value: credentials.password },
      ]
    : []

  return (
    <Dialog open={credentials !== null} onOpenChange={(o) => !o && onClose()}>
      <DialogContent
        className="sm:max-w-md"
        onOpenAutoFocus={(e) => e.preventDefault()}
      >
        <div className="flex flex-col gap-5">
          <DialogHeader>
            <DialogTitle>{c.title}</DialogTitle>
            <DialogDescription>
              {credentials
                ? `${t.engines[credentials.engine]} · ${c.description}`
                : c.description}
            </DialogDescription>
          </DialogHeader>
          <Callout
            variant="caution"
            size="xs"
            icon={KeyRoundIcon}
            lead={c.onceLead}
          >
            {c.onceBody}
          </Callout>
          <div className="flex flex-col gap-4">
            {rows.map((row) => (
              <Field key={row.id}>
                <FieldLabel htmlFor={`db-cred-${row.id}`}>
                  {row.label}
                </FieldLabel>
                <InputGroup>
                  <InputGroupInput
                    id={`db-cred-${row.id}`}
                    readOnly
                    value={row.value}
                    className="text-gray-alpha-700 tabular-nums"
                    onFocus={(e) => e.currentTarget.select()}
                  />
                  <InputGroupAddon align="inline-end">
                    <CopyButton
                      value={row.value}
                      label={c.copy}
                      copiedLabel={c.copied}
                      size="icon-xs"
                    />
                  </InputGroupAddon>
                </InputGroup>
              </Field>
            ))}
          </div>
          <DialogFooter>
            <Button type="button" onClick={onClose}>
              {c.done}
            </Button>
          </DialogFooter>
        </div>
      </DialogContent>
    </Dialog>
  )
}
