import { defineMessages } from "@/i18n"

import type { DrillChecked } from "./drill-types"

const plural = (n: number, one: string, many: string) =>
  `${n.toLocaleString("en")} ${n === 1 ? one : many}`

/** "3 databases, 42 tables" and what else a passed test counted. */
function summaryEn(c: DrillChecked) {
  const dbs = c.databases ?? []
  const tables = dbs.reduce((n, d) => n + d.tables, 0)
  const rows = dbs.every((d) => d.rows !== undefined)
    ? dbs.reduce((n, d) => n + (d.rows ?? 0), 0)
    : null
  const parts: string[] = []
  if (dbs.length > 0) {
    parts.push(plural(dbs.length, "database", "databases"))
    parts.push(plural(tables, "table", "tables"))
    if (rows !== null) parts.push(plural(rows, "row", "rows"))
  }
  if (c.files !== undefined) parts.push(plural(c.files, "file", "files"))
  if (c.mail_messages != null) {
    parts.push(plural(c.mail_messages, "message", "messages"))
  }
  return parts.join(", ")
}

function summaryTr(c: DrillChecked) {
  const dbs = c.databases ?? []
  const num = (n: number) => n.toLocaleString("tr")
  const tables = dbs.reduce((n, d) => n + d.tables, 0)
  const rows = dbs.every((d) => d.rows !== undefined)
    ? dbs.reduce((n, d) => n + (d.rows ?? 0), 0)
    : null
  const parts: string[] = []
  if (dbs.length > 0) {
    parts.push(`${num(dbs.length)} veritabanı`)
    parts.push(`${num(tables)} tablo`)
    if (rows !== null) parts.push(`${num(rows)} satır`)
  }
  if (c.files !== undefined) parts.push(`${num(c.files)} dosya`)
  if (c.mail_messages != null) parts.push(`${num(c.mail_messages)} ileti`)
  return parts.join(", ")
}

export const drillMessages = defineMessages({
  en: {
    title: "Restore test",
    description:
      "A backup is only trusted once it has been restored. A test reads the latest backup completely and restores its databases into throwaway databases; the live site is never touched.",
    test: "Test restore",
    started: "Restore test started",
    columns: { restoreTest: "Restore test" },
    status: {
      running: "Running",
      ok: "Passed",
      failed: "Failed",
      untested: "Not tested",
    },
    rows: {
      last: "Last test",
      checked: "Checked",
      error: "Error",
      backup: "Backup",
    },
    never: "Never tested",
    runningSince: (when: string) => `Started ${when}`,
    lastTest: (status: string, when: string) => `${status}, ${when}`,
    summary: summaryEn,
    nothingCounted: "Backup read completely",
    backupOf: (when: string, destination: string | null) =>
      destination ? `${when} on ${destination}` : when,
    backupRemoved: "Removed since",
    noBackup: "Create a backup first, then it can be tested.",
  },
  tr: {
    title: "Geri yükleme testi",
    description:
      "Bir yedeğe, geri yüklenene kadar güvenilmez. Test, son yedeği baştan sona okur ve veritabanlarını geçici veritabanlarına geri yükler; canlı siteye dokunulmaz.",
    test: "Geri yüklemeyi test et",
    started: "Geri yükleme testi başladı",
    columns: { restoreTest: "Geri yükleme testi" },
    status: {
      running: "Çalışıyor",
      ok: "Başarılı",
      failed: "Başarısız",
      untested: "Test edilmedi",
    },
    rows: {
      last: "Son test",
      checked: "Kontrol edilen",
      error: "Hata",
      backup: "Yedek",
    },
    never: "Hiç test edilmedi",
    runningSince: (when: string) => `${when} başladı`,
    lastTest: (status: string, when: string) => `${status}, ${when}`,
    summary: summaryTr,
    nothingCounted: "Yedek baştan sona okundu",
    backupOf: (when: string, destination: string | null) =>
      destination ? `${when}, ${destination}` : when,
    backupRemoved: "Sonradan silindi",
    noBackup: "Önce bir yedek al, sonra test edilebilir.",
  },
})
