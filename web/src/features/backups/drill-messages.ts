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
    title: "Restore Test",
    description:
      "A backup is only trusted once it has been restored. A test restores its databases into throwaway ones; the live site is never touched.",
    test: "Test Restore",
    started: "Restore test started",
    columns: { restoreTest: "Restore Test" },
    status: {
      running: "Running",
      ok: "Passed",
      failed: "Failed",
      untested: "Not Tested",
      stale: "Outdated",
    },
    rows: {
      last: "Last Test",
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
    overview: {
      title: "Restore Tests",
      columns: {
        subscription: "Project",
        lastTest: "Last Test",
        tested: "Tested",
        checked: "Checked",
      },
      filter: {
        label: "Status",
        failed: "Failed",
        untested: "Not Tested",
        ok: "Passed",
      },
      search: "Search by domain",
      testNow: "Test Now",
      ownSchedule: "Own Schedule",
      noSchedule: "No Schedule",
      never: "Never",
      empty: {
        title: "Nothing to test yet",
        description: "Projects show up here once they have a finished backup.",
      },
      openBackups: "Open Backups",
      actionsFor: (domain: string) => `Actions for ${domain}`,
      plans: {
        column: "Restore Tests",
        failed: (n: number) => `${n} failed`,
        untested: (n: number) => `${n} untested`,
        allPassed: "All Passed",
      },
    },
  },
  tr: {
    title: "Geri Yükleme Testi",
    description:
      "Bir yedeğe, geri yüklenene kadar güvenilmez. Test, veritabanlarını geçici veritabanlarına geri yükler; canlı siteye dokunulmaz.",
    test: "Geri Yüklemeyi Test Et",
    started: "Geri yükleme testi başladı",
    columns: { restoreTest: "Geri Yükleme Testi" },
    status: {
      running: "Çalışıyor",
      ok: "Başarılı",
      failed: "Başarısız",
      untested: "Test Edilmedi",
      stale: "Eskimiş",
    },
    rows: {
      last: "Son Test",
      checked: "Kontrol Edilen",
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
    overview: {
      title: "Geri Yükleme Testleri",
      columns: {
        subscription: "Proje",
        lastTest: "Son Test",
        tested: "Test Tarihi",
        checked: "Kontrol Edilen",
      },
      filter: {
        label: "Durum",
        failed: "Başarısız",
        untested: "Test Edilmemiş",
        ok: "Başarılı",
      },
      search: "Alan adına göre ara",
      testNow: "Şimdi Test Et",
      ownSchedule: "Kendi Zamanlaması",
      noSchedule: "Zamanlama Yok",
      never: "Hiç",
      empty: {
        title: "Henüz test edilecek bir şey yok",
        description: "Tamamlanmış bir yedeği olan projeler burada görünür.",
      },
      openBackups: "Yedekleri Aç",
      actionsFor: (domain: string) => `${domain} işlemleri`,
      plans: {
        column: "Geri Yükleme Testleri",
        failed: (n: number) => `${n} başarısız`,
        untested: (n: number) => `${n} test edilmemiş`,
        allPassed: "Hepsi Başarılı",
      },
    },
  },
})
