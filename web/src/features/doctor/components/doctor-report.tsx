import { StethoscopeIcon } from "lucide-react"

import { Callout } from "@/components/shared/callout"
import { useMessages } from "@/i18n"

import { doctorMessages } from "../messages"
import type { DoctorReport as Report } from "../types"
import { ChecksTable } from "./checks-table"

/** The doctor result: a summary callout over the checks table (Diagnostics, setup summary). */
export function DoctorReport({ report }: { report: Report }) {
  const t = useMessages(doctorMessages)
  return (
    <>
      <Callout
        icon={StethoscopeIcon}
        variant={report.ok ? "info" : "caution"}
        lead={report.ok ? t.ok : t.notOk}
      >
        {[
          t.summary.pass(report.pass),
          t.summary.warn(report.warn),
          t.summary.fail(report.fail),
        ].join(" · ")}
      </Callout>
      <ChecksTable checks={report.checks} />
    </>
  )
}
