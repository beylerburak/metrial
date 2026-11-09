import {
  CircleCheckIcon,
  OctagonAlertIcon,
  StethoscopeIcon,
  TriangleAlertIcon,
} from "lucide-react"

import {
  DataView,
  MutedCell,
  PrimaryCell,
  type DataViewColumn,
  type DataViewFilter,
} from "@/components/shared/data-view"
import { Badge } from "@/components/ui/badge"
import { useMessages } from "@/i18n"

import { useCheckText } from "../hooks/use-check-text"
import { doctorMessages } from "../messages"
import type { CheckStatus, DoctorCheck } from "../types"

const VARIANT = {
  pass: "success",
  warn: "warning",
  fail: "destructive",
} as const satisfies Record<CheckStatus, string>

const ICON = {
  pass: CircleCheckIcon,
  warn: TriangleAlertIcon,
  fail: OctagonAlertIcon,
} as const satisfies Record<CheckStatus, unknown>

const ORDER = { fail: 0, warn: 1, pass: 2 }

/** Failed checks first, then warnings; otherwise the server's order. */
function sorted(checks: DoctorCheck[]) {
  return [...checks].sort((a, b) => ORDER[a.status] - ORDER[b.status])
}

/** The diagnostics checks: message with its hint underneath, status badge, check id. */
export function ChecksTable({ checks }: { checks: DoctorCheck[] }) {
  const t = useMessages(doctorMessages)
  const text = useCheckText()

  const columns: DataViewColumn<DoctorCheck>[] = [
    {
      id: "result",
      header: t.columns.result,
      width: "minmax(14rem,3fr)",
      hideable: false,
      cell: (c) => {
        const { message, hint } = text(c)
        return (
          <PrimaryCell
            icon={ICON[c.status]}
            title={message}
            subtitle={hint ? `${t.hint}: ${hint}` : undefined}
          />
        )
      },
    },
    {
      id: "status",
      header: t.columns.status,
      width: "max-content",
      cell: (c) => (
        <Badge size="sm" variant={VARIANT[c.status]}>
          {t.status[c.status]}
        </Badge>
      ),
    },
    {
      id: "check",
      header: t.columns.check,
      width: "minmax(0,1.2fr)",
      hideBelow: "md",
      cell: (c) => <MutedCell mono>{c.id}</MutedCell>,
    },
  ]

  const filters: DataViewFilter<DoctorCheck>[] = [
    {
      id: "status",
      label: t.filterStatus,
      pinned: true,
      options: (["fail", "warn", "pass"] as const).map((value) => ({
        value,
        label: t.status[value],
      })),
      value: (c) => c.status,
    },
  ]

  return (
    <DataView
      id="doctor-checks"
      rows={sorted(checks)}
      columns={columns}
      filters={filters}
      getRowId={(c) => `${c.id}|${c.key ?? c.message}|${c.message}`}
      search={(c) => {
        const { message, hint } = text(c)
        return `${c.id} ${message} ${hint ?? ""}`
      }}
      searchPlaceholder={t.search}
      pageSize={0}
      empty={{
        icon: <StethoscopeIcon />,
        title: t.empty.title,
        description: t.empty.description,
      }}
    />
  )
}
