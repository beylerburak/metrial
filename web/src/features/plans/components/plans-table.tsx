import type { UseQueryResult } from "@tanstack/react-query"
import { PackageIcon, PencilIcon, Trash2Icon } from "lucide-react"
import { useState } from "react"

import { ConfirmDialog } from "@/components/shared/confirm-dialog"
import { OpenCreateButton } from "@/components/shared/create-side-peek"
import {
  DataView,
  PrimaryCell,
  optionsFrom,
  type DataViewColumn,
  type DataViewFilter,
} from "@/components/shared/data-view"
import { EditSidePeek } from "@/components/shared/edit-side-peek"
import { RowActionsMenu } from "@/components/shared/row-actions-menu"
import { TierBadge, containerTiersMessages } from "@/features/container-tiers"
import { commonMessages, useMessages } from "@/i18n"
import { ApiError } from "@/lib/api-client"
import { useErrorMessage } from "@/lib/use-error-message"
import { useFormatters } from "@/lib/use-formatters"

import { useDeletePlan, useUpdatePlan } from "../hooks/use-plan-mutations"
import { toNewPlan } from "../lib/new-plan"
import { plansMessages } from "../messages"
import type { Plan } from "../types"
import { PlanFormFields } from "./plan-form-fields"

export function PlansTable({
  query,
  readOnly = false,
}: {
  query: UseQueryResult<Plan[]>
  /** Staff see the plans but cannot create, edit or delete them. */
  readOnly?: boolean
}) {
  const t = useMessages(plansMessages)
  const common = useMessages(commonMessages)
  const { formatLimit, formatLimitMegabytes } = useFormatters()
  // 0 = unlimited sorts after every limit.
  const sortLimit = (n: number) => (n > 0 ? n : Number.POSITIVE_INFINITY)
  const errorMessage = useErrorMessage()
  const [editing, setEditing] = useState<Plan | null>(null)
  const [deleting, setDeleting] = useState<Plan | null>(null)
  const update = useUpdatePlan()
  const remove = useDeletePlan()
  const tiers = useMessages(containerTiersMessages)
  const { columns: c } = t

  const shellLabel = (plan: Plan) => t.form[plan.shell_access]

  const number = (id: keyof Plan, header: string): DataViewColumn<Plan> => ({
    id,
    header,
    width: "max-content",
    align: "right",
    hideBelow: "lg",
    className: "tabular-nums",
    cell: (plan) => formatLimit(plan[id] as number),
    sortValue: (plan) => sortLimit(plan[id] as number),
  })

  const columns: DataViewColumn<Plan>[] = [
    {
      id: "name",
      header: c.name,
      width: "minmax(12rem,2fr)",
      hideable: false,
      cell: (plan) => (
        <PrimaryCell
          icon={PackageIcon}
          title={plan.name}
          subtitle={`PHP ${plan.php_version} · ${shellLabel(plan)}`}
        />
      ),
      sortValue: (plan) => plan.name,
    },
    {
      id: "disk",
      header: c.disk,
      width: "max-content",
      align: "right",
      className: "tabular-nums",
      cell: (plan) => formatLimitMegabytes(plan.disk_mb),
      sortValue: (plan) => sortLimit(plan.disk_mb),
    },
    {
      id: "traffic",
      header: c.traffic,
      width: "max-content",
      align: "right",
      hideBelow: "sm",
      className: "tabular-nums",
      cell: (plan) => formatLimitMegabytes(plan.traffic_mb),
      sortValue: (plan) => sortLimit(plan.traffic_mb),
    },
    number("max_domains", c.domains),
    number("max_databases", c.databases),
    number("max_mailboxes", c.mailboxes),
    {
      id: "container_tier",
      header: c.tier,
      width: "max-content",
      hideBelow: "md",
      cell: (plan) => <TierBadge tier={plan.container_tier} />,
      sortValue: (plan) => (plan.container_tier === "extended" ? 1 : 0),
    },
    {
      id: "backup_max_count",
      header: c.backups,
      width: "max-content",
      align: "right",
      hideBelow: "lg",
      className: "tabular-nums",
      cell: (plan) => formatLimit(plan.backup_max_count),
      sortValue: (plan) => sortLimit(plan.backup_max_count),
    },
  ]

  const filters: DataViewFilter<Plan>[] = [
    {
      id: "php",
      label: c.php,
      pinned: true,
      options: (rows) =>
        optionsFrom(
          rows,
          (plan) => plan.php_version,
          (v) => `PHP ${v}`
        ),
      value: (plan) => plan.php_version,
    },
    {
      id: "shell",
      label: t.form.shell,
      options: (["none", "sftp", "ssh"] as const).map((value) => ({
        value,
        label: t.form[value],
      })),
      value: (plan) => plan.shell_access,
    },
    {
      id: "container_tier",
      label: c.tier,
      options: (["standard", "extended"] as const).map((value) => ({
        value,
        label: tiers.tiers[value],
      })),
      value: (plan) => plan.container_tier,
    },
  ]

  return (
    <>
      <DataView
        id="plans"
        query={query}
        columns={columns}
        filters={filters}
        getRowId={(plan) => plan.id}
        onRowClick={readOnly ? undefined : setEditing}
        rowLabel={(plan) => plan.name}
        search={(plan) => `${plan.name} ${plan.php_version}`}
        searchPlaceholder={t.search}
        defaultSort={{ id: "name", desc: false }}
        empty={{
          icon: <PackageIcon />,
          title: t.empty.title,
          description: t.empty.description,
          action: readOnly ? undefined : <OpenCreateButton label={t.add} />,
        }}
        rowActions={
          readOnly
            ? undefined
            : (plan) => (
                <RowActionsMenu
                  label={t.actionsFor(plan.name)}
                  actions={[
                    {
                      label: common.edit,
                      icon: PencilIcon,
                      onSelect: () => setEditing(plan),
                    },
                    {
                      label: common.delete,
                      icon: Trash2Icon,
                      destructive: true,
                      onSelect: () => setDeleting(plan),
                    },
                  ]}
                />
              )
        }
      />
      <EditSidePeek
        key={editing?.id}
        open={editing !== null}
        onOpenChange={(open) => !open && setEditing(null)}
        mutation={update}
        toPayload={(form) => ({ ...toNewPlan(form), id: editing?.id ?? 0 })}
        icon={PackageIcon}
        title={t.edit.title}
        // 409 is also "a subscription needs a higher container tier": show the server's text.
        conflictMessage={
          update.error instanceof ApiError &&
          update.error.code === "already_exists"
            ? t.form.duplicate
            : undefined
        }
      >
        {editing ? <PlanFormFields plan={editing} /> : null}
      </EditSidePeek>
      <ConfirmDialog
        open={deleting !== null}
        onOpenChange={(open) => {
          if (!open) {
            setDeleting(null)
            remove.reset()
          }
        }}
        title={t.deleteDialog.title}
        description={t.deleteDialog.description(deleting?.name ?? "")}
        submitLabel={t.deleteDialog.submit}
        destructive
        isPending={remove.isPending}
        error={
          remove.isError
            ? errorMessage(remove.error, { 409: t.deleteDialog.inUse })
            : null
        }
        onConfirm={() =>
          deleting &&
          remove.mutate(deleting, { onSuccess: () => setDeleting(null) })
        }
      />
    </>
  )
}
