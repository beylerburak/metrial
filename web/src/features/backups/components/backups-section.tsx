import { CircleCheckIcon } from "lucide-react"
import { useState } from "react"
import { toast } from "sonner"

import { Callout } from "@/components/shared/callout"
import { ConfirmDialog } from "@/components/shared/confirm-dialog"
import { SectionHeader } from "@/components/shared/section-card"
import { Button } from "@/components/ui/button"
import { useIsAdmin, useIsOperator } from "@/features/auth"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"
import { siteName } from "@/lib/project-name"

import {
  useBackupQuota,
  useBackups,
  useRecoveryKey,
  useRemoveBackup,
} from "../hooks/use-backups"
import { useDrills } from "../hooks/use-drills"
import { backupsMessages } from "../messages"
import type { Backup, RecoveryKey, Restored } from "../types"
import { BackupsTable } from "./backups-table"
import { CreateBackupAction } from "./create-backup-action"
import { DestinationsSection } from "./destinations-section"
import { RecoveryKeyDialog } from "./recovery-key-dialog"
import { ProjectPlans } from "./project-plans"
import { QuotaUsage } from "./quota-usage"
import { RestorePeek } from "./restore-peek"
import { RestoreTestSection } from "./restore-test-section"

/** Restore points: quota, archives with a row menu, restore peek. Used on the page and the tab. */
export function BackupsSection({
  subscriptionId,
}: {
  subscriptionId?: number
}) {
  const t = useMessages(backupsMessages)
  const errorMessage = useErrorMessage()
  const backups = useBackups(subscriptionId)
  const quota = useBackupQuota(subscriptionId)
  const drills = useDrills(subscriptionId)
  const remove = useRemoveBackup()
  const isOperator = useIsOperator()
  const isAdmin = useIsAdmin()
  const recovery = useRecoveryKey()
  const [keyFor, setKeyFor] = useState<Backup | null>(null)
  const [recoveryKey, setRecoveryKey] = useState<RecoveryKey | null>(null)
  const [restoring, setRestoring] = useState<Backup | null>(null)
  const [removing, setRemoving] = useState<Backup | null>(null)
  const [restored, setRestored] = useState<Restored | null>(null)
  const isFirstRun =
    !!subscriptionId && !backups.error && backups.data?.length === 0
  const credentials = restored?.databases.filter((d) => d.password) ?? []

  return (
    <>
      {subscriptionId && isAdmin ? <ProjectPlans project={subscriptionId} /> : null}
      <section className="flex min-w-0 flex-col gap-3">
        {/* The top-level page has the create button in its own header. */}
        <SectionHeader
          title={t.restorePoints}
          description={t.description}
          actions={
            subscriptionId && !isFirstRun ? (
              <CreateBackupAction subscriptionId={subscriptionId} />
            ) : null
          }
        />
        {restored ? (
          <>
            <Callout
              icon={CircleCheckIcon}
              lead={t.restoreDone.lead}
              action={
                <Button
                  variant="outline"
                  size="sm"
                  onClick={() => setRestored(null)}
                >
                  {t.restoreDone.dismiss}
                </Button>
              }
            >
              {t.restoreDone.body(restored.subscription_id)}
            </Callout>
            {credentials.length > 0 ? (
              <div className="flex flex-col gap-2">
                <p className="text-sm text-secondary">
                  {t.restoreDone.credentials}
                </p>
                <ul className="m-0 list-none divide-y divide-gray-alpha-150 rounded-xl border border-gray-alpha-150 p-0">
                  {credentials.map((d) => (
                    <li
                      key={d.name}
                      className="flex flex-wrap justify-between gap-2 px-4 py-3 text-sm tabular-nums"
                    >
                      <span className="text-secondary">{d.name}</span>
                      <span className="text-gray-alpha-700">{d.password}</span>
                    </li>
                  ))}
                </ul>
              </div>
            ) : null}
          </>
        ) : null}
        <BackupsTable
          query={backups}
          hideDomain={!!subscriptionId}
          drills={subscriptionId ? drills.data : undefined}
          emptyAction={
            subscriptionId ? (
              <CreateBackupAction subscriptionId={subscriptionId} />
            ) : undefined
          }
          onRestore={(b) => {
            setRestored(null)
            setRestoring(b)
          }}
          onRemove={(b) => {
            remove.reset()
            setRemoving(b)
          }}
          onRecoveryKey={(b) => {
            recovery.reset()
            setKeyFor(b)
          }}
        />
        {quota.data ? <QuotaUsage quota={quota.data} /> : null}
        <RestorePeek
          backup={restoring}
          onClose={() => setRestoring(null)}
          onRestored={setRestored}
        />
        <ConfirmDialog
          open={!!keyFor}
          onOpenChange={(open) => !open && setKeyFor(null)}
          title={t.recoveryKey.confirmTitle}
          description={t.recoveryKey.confirmDescription}
          submitLabel={t.recoveryKey.confirmSubmit}
          isPending={recovery.isPending}
          error={recovery.error ? errorMessage(recovery.error) : null}
          onConfirm={() =>
            keyFor &&
            recovery.mutate(keyFor.id, {
              onSuccess: (key) => {
                setKeyFor(null)
                setRecoveryKey(key)
              },
            })
          }
        />
        <RecoveryKeyDialog
          recoveryKey={recoveryKey}
          onClose={() => setRecoveryKey(null)}
        />
        <ConfirmDialog
          open={!!removing}
          onOpenChange={(open) => !open && setRemoving(null)}
          title={t.removeDialog.title(siteName(removing?.domain ?? ""))}
          description={t.removeDialog.description}
          submitLabel={
            remove.error ? t.removeDialog.force : t.removeDialog.submit
          }
          destructive
          isPending={remove.isPending}
          error={remove.error ? errorMessage(remove.error) : null}
          onConfirm={() =>
            removing &&
            remove.mutate(
              { id: removing.id, force: !!remove.error },
              {
                onSuccess: () => {
                  setRemoving(null)
                  toast.success(t.removedToast)
                },
              }
            )
          }
        />
      </section>
      {subscriptionId && !isFirstRun && backups.data ? (
        <RestoreTestSection
          subscriptionId={subscriptionId}
          backups={backups.data}
        />
      ) : null}
      {/* Customers manage their own destinations here; admins have the Backup storage page. */}
      {subscriptionId && !isOperator ? (
        <DestinationsSection returnSearch="tab=backups" />
      ) : null}
    </>
  )
}
