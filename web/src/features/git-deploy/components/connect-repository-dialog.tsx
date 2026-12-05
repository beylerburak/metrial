import { CircleAlertIcon } from "lucide-react"
import { useState, type FormEvent } from "react"

import { Alert, AlertDescription } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import {
  Collapsible,
  CollapsibleContent,
  CollapsibleTrigger,
} from "@/components/ui/collapsible"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogFootnote,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { Spinner } from "@/components/ui/spinner"
import { Switch } from "@/components/ui/switch"
import { Textarea } from "@/components/ui/textarea"
import { commonMessages, useMessages } from "@/i18n"
import { readString } from "@/lib/form-data"
import { useErrorMessage } from "@/lib/use-error-message"

import { useSaveSiteGit } from "../hooks/use-site-git-mutations"
import { gitDeployMessages } from "../messages"
import type { SiteGit } from "../types"

type ConnectRepositoryDialogProps = {
  domainId: number
  /** The current connection when editing; `null` to connect a new repository. */
  repo: SiteGit | null
  open: boolean
  onOpenChange: (open: boolean) => void
}

/** Modal form for a site's repository, branch, subdirectory and deploy options. */
export function ConnectRepositoryDialog({
  open,
  onOpenChange,
  ...props
}: ConnectRepositoryDialogProps) {
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      {open ? <ConnectForm {...props} onOpenChange={onOpenChange} /> : null}
    </Dialog>
  )
}

/** Mounted per opening, so the fields start from the saved values each time. */
function ConnectForm({
  domainId,
  repo,
  onOpenChange,
}: Omit<ConnectRepositoryDialogProps, "open">) {
  const t = useMessages(gitDeployMessages)
  const common = useMessages(commonMessages)
  const mutation = useSaveSiteGit(domainId)
  const errorMessage = useErrorMessage()
  const d = t.dialog
  const [autoDeploy, setAutoDeploy] = useState(repo?.auto_deploy ?? true)
  const [advanced, setAdvanced] = useState(
    Boolean(
      repo &&
      (repo.watch_paths.length > 0 ||
        repo.shared_paths?.length > 0 ||
        repo.keep_releases !== 5)
    )
  )

  function close() {
    if (!mutation.isPending) {
      onOpenChange(false)
    }
  }

  function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    const form = new FormData(event.currentTarget)
    mutation.mutate(
      {
        url: readString(form, "url"),
        branch: readString(form, "branch"),
        subdir: readString(form, "subdir"),
        watch_paths: readString(form, "watch_paths")
          .split("\n")
          .map((line) => line.trim())
          .filter(Boolean),
        shared_paths: readString(form, "shared_paths")
          .split(/[,\n]/)
          .map((path) => path.trim())
          .filter(Boolean),
        auto_deploy: autoDeploy,
        keep_releases: Number(readString(form, "keep_releases")) || 5,
      },
      { onSuccess: () => onOpenChange(false) }
    )
  }

  return (
    <DialogContent
      className="gap-0 p-0 sm:max-w-lg"
      onInteractOutside={(e) => mutation.isPending && e.preventDefault()}
      onEscapeKeyDown={(e) => mutation.isPending && e.preventDefault()}
    >
      <form onSubmit={handleSubmit} className="flex max-h-[85vh] flex-col">
        <DialogHeader className="p-5 pb-4">
          <DialogTitle>{repo ? d.editTitle : d.connectTitle}</DialogTitle>
          <DialogDescription>{d.description}</DialogDescription>
        </DialogHeader>

        <div className="flex min-h-0 flex-col gap-4 overflow-y-auto px-5 pb-5">
          <Field>
            <FieldLabel htmlFor="git-url">{d.url}</FieldLabel>
            <Input
              id="git-url"
              name="url"
              defaultValue={repo?.url ?? ""}
              placeholder={d.urlPlaceholder}
              autoComplete="off"
              autoCapitalize="off"
              spellCheck={false}
              required
              autoFocus
            />
            <FieldDescription>{d.urlHint}</FieldDescription>
          </Field>
          <div className="grid gap-4 sm:grid-cols-2">
            <Field>
              <FieldLabel htmlFor="git-branch">{d.branch}</FieldLabel>
              <Input
                id="git-branch"
                name="branch"
                defaultValue={repo?.branch ?? "main"}
                autoComplete="off"
                autoCapitalize="off"
                spellCheck={false}
                required
              />
            </Field>
            <Field>
              <FieldLabel htmlFor="git-subdir">{d.subdir}</FieldLabel>
              <Input
                id="git-subdir"
                name="subdir"
                defaultValue={repo?.subdir ?? ""}
                placeholder={d.subdirPlaceholder}
                autoComplete="off"
                autoCapitalize="off"
                spellCheck={false}
              />
            </Field>
          </div>
          <FieldDescription>{d.subdirHint}</FieldDescription>

          <Collapsible open={advanced} onOpenChange={setAdvanced}>
            <CollapsibleTrigger asChild>
              <Button type="button" variant="outline" size="sm">
                {d.advanced}
              </Button>
            </CollapsibleTrigger>
            {/* Not unmounted when closed, so the fields keep their values. */}
            <CollapsibleContent forceMount>
              <div className="flex flex-col gap-4 pt-4">
                <Field>
                  <FieldLabel htmlFor="git-watch">{d.watchPaths}</FieldLabel>
                  <Textarea
                    id="git-watch"
                    name="watch_paths"
                    defaultValue={repo?.watch_paths.join("\n") ?? ""}
                    placeholder={d.watchPathsPlaceholder}
                    className="font-mono"
                    rows={3}
                    spellCheck={false}
                  />
                  <FieldDescription>{d.watchPathsHint}</FieldDescription>
                </Field>
                <Field>
                  <FieldLabel htmlFor="git-shared">{d.sharedPaths}</FieldLabel>
                  <Textarea
                    id="git-shared"
                    name="shared_paths"
                    defaultValue={repo?.shared_paths?.join("\n") ?? ""}
                    placeholder={d.sharedPathsPlaceholder}
                    className="font-mono"
                    rows={3}
                    spellCheck={false}
                  />
                  <FieldDescription>{d.sharedPathsHint}</FieldDescription>
                </Field>
                <Field>
                  <FieldLabel htmlFor="git-keep">{d.keepReleases}</FieldLabel>
                  <Input
                    id="git-keep"
                    name="keep_releases"
                    type="number"
                    min={1}
                    max={50}
                    defaultValue={repo?.keep_releases ?? 5}
                    className="w-28"
                  />
                  <FieldDescription>{d.keepReleasesHint}</FieldDescription>
                </Field>
                <div className="flex items-center justify-between gap-4">
                  <div className="flex min-w-0 flex-col">
                    <label htmlFor="git-auto" className="text-sm font-medium">
                      {d.autoDeploy}
                    </label>
                    <p className="text-[13px] leading-[18px] text-secondary">
                      {d.autoDeployHint}
                    </p>
                  </div>
                  <Switch
                    id="git-auto"
                    checked={autoDeploy}
                    onCheckedChange={setAutoDeploy}
                  />
                </div>
              </div>
            </CollapsibleContent>
          </Collapsible>

          {mutation.isError ? (
            <Alert variant="destructive">
              <CircleAlertIcon />
              <AlertDescription>
                {errorMessage(mutation.error, { 400: d.invalid })}
              </AlertDescription>
            </Alert>
          ) : null}
        </div>

        <DialogFooter className="border-t px-5 py-4 sm:items-center">
          <Button
            type="button"
            variant="outline"
            disabled={mutation.isPending}
            onClick={close}
          >
            {common.cancel}
          </Button>
          <Button type="submit" disabled={mutation.isPending}>
            {mutation.isPending ? <Spinner /> : null}
            {repo ? d.editSubmit : d.connectSubmit}
          </Button>
        </DialogFooter>
        {repo ? null : (
          <DialogFootnote className="m-0">{d.footnote}</DialogFootnote>
        )}
      </form>
    </DialogContent>
  )
}
