import { CircleAlertIcon, PackageIcon, XIcon } from "lucide-react"
import { useState } from "react"
import { useNavigate } from "react-router"

import { IconTile } from "@/components/shared/icon-tile"
import { SectionHeader } from "@/components/shared/section-card"
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import {
  Sheet,
  SheetClose,
  SheetContent,
  SheetDescription,
  SheetTitle,
} from "@/components/ui/sheet"
import { Skeleton } from "@/components/ui/skeleton"
import { Spinner } from "@/components/ui/spinner"
import { commonMessages, useLocalizedPath, useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { usePlan } from "../hooks/use-import"
import { importMessages } from "../messages"
import {
  DEFAULT_TOGGLES,
  OptionsToggles,
  type Toggles,
} from "./options-toggles"
import { PlanBody } from "./plan-body"
import { useStartImport } from "./start-import-dialog"

export function PlanPeek({
  sourceId,
  keyName,
  onClose,
}: {
  sourceId: number
  /** Main domain of the subscription; null = closed. */
  keyName: string | null
  onClose: () => void
}) {
  return keyName ? (
    <PlanPeekBody
      key={keyName}
      sourceId={sourceId}
      keyName={keyName}
      onClose={onClose}
    />
  ) : null
}

function Section({
  title,
  hint,
  children,
}: {
  title: string
  hint?: string
  children: React.ReactNode
}) {
  return (
    <section className="flex flex-col gap-2">
      <SectionHeader title={title} description={hint} as="h3" />
      {children}
    </section>
  )
}

function PlanPeekBody({
  sourceId,
  keyName,
  onClose,
}: {
  sourceId: number
  keyName: string
  onClose: () => void
}) {
  const t = useMessages(importMessages)
  const p = t.plan
  const common = useMessages(commonMessages)
  const errorMessage = useErrorMessage()
  const navigate = useNavigate()
  const localize = useLocalizedPath()
  const [toggles, setToggles] = useState<Toggles>(DEFAULT_TOGGLES)
  const query = usePlan(sourceId, keyName, toggles)
  const { run, isPending } = useStartImport(sourceId)
  const plan = query.data
  const ready = !!plan && plan.ready && !query.isFetching

  function start() {
    if (!plan) return
    run([keyName], { [keyName]: plan.digest }, toggles, ([result]) => {
      if (result?.plan_changed) {
        void query.refetch()
        return
      }
      const id = result?.run?.id
      if (!id) return
      onClose()
      void navigate(localize(`/settings/import/runs/${id}`))
    })
  }

  return (
    <Sheet open onOpenChange={(next) => !next && onClose()}>
      <SheetContent
        side="right"
        showCloseButton={false}
        className="gap-0 p-0 data-[side=right]:w-full data-[side=right]:sm:max-w-[37.5rem]"
      >
        <div className="flex items-center px-6 pt-6 pr-14">
          <SheetTitle className="flex min-w-0 items-center gap-2 text-lg font-medium text-foreground">
            <IconTile
              size="sm"
              className="size-11 shrink-0 border-border shadow-none"
            >
              <PackageIcon />
            </IconTile>
            <span className="truncate">{p.title(keyName)}</span>
            {query.isFetching && plan ? <Spinner className="shrink-0" /> : null}
          </SheetTitle>
          <SheetDescription className="sr-only">
            {p.description}
          </SheetDescription>
          <SheetClose
            className="absolute top-5 right-5 rounded-xs opacity-70 focus-ring transition-opacity hover:opacity-100 [&_svg]:size-5 [&_svg]:stroke-[1.5]"
            aria-label={common.close}
          >
            <XIcon />
          </SheetClose>
        </div>

        <div className="flex min-h-0 flex-1 flex-col gap-6 overflow-y-auto px-7 pt-4 pb-6">
          <p className="text-sm text-secondary">{p.description}</p>
          <Section title={p.options}>
            <OptionsToggles value={toggles} onChange={setToggles} withHints />
          </Section>

          {query.isPending ? (
            <div
              className="flex flex-col gap-3"
              role="status"
              aria-label={p.loading}
            >
              <p className="flex items-center gap-2 text-sm text-secondary">
                <Spinner />
                {p.loading}
              </p>
              <Skeleton className="h-24 w-full rounded-xl" />
              <Skeleton className="h-24 w-full rounded-xl" />
              <Skeleton className="h-32 w-full rounded-xl" />
            </div>
          ) : query.isError ? (
            <Alert variant="destructive">
              <CircleAlertIcon />
              <AlertTitle>{p.failed}</AlertTitle>
              <AlertDescription>
                {errorMessage(query.error)}
                <div className="mt-2">
                  <Button
                    variant="outline"
                    size="sm"
                    onClick={() => void query.refetch()}
                  >
                    {p.retry}
                  </Button>
                </div>
              </AlertDescription>
            </Alert>
          ) : plan ? (
            <PlanBody plan={plan} />
          ) : null}
        </div>

        <div className="flex justify-end gap-2 border-t p-4">
          <SheetClose asChild>
            <Button type="button" variant="outline">
              {p.close}
            </Button>
          </SheetClose>
          <Button disabled={!ready || isPending} onClick={start}>
            {isPending ? <Spinner /> : null}
            {isPending ? p.starting : p.import}
          </Button>
        </div>
      </SheetContent>
    </Sheet>
  )
}
