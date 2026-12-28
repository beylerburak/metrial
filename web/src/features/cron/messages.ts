import { defineRecordMessages } from "@/i18n"

import type { Description } from "./lib/schedule"

const EN_DAYS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]
const EN_MONTHS = [
  "Jan",
  "Feb",
  "Mar",
  "Apr",
  "May",
  "Jun",
  "Jul",
  "Aug",
  "Sep",
  "Oct",
  "Nov",
  "Dec",
]
const TR_DAYS = ["Paz", "Pzt", "Sal", "Çar", "Per", "Cum", "Cmt"]
const TR_MONTHS = [
  "Oca",
  "Şub",
  "Mar",
  "Nis",
  "May",
  "Haz",
  "Tem",
  "Ağu",
  "Eyl",
  "Eki",
  "Kas",
  "Ara",
]

const list = (values: number[], name: (v: number) => string = String) =>
  values.map(name).join(", ")

function describeEn(d: Description): string {
  const months = d.months
    ? ` in ${list(d.months, (m) => EN_MONTHS[m - 1])}`
    : ""
  const days = (() => {
    switch (d.days.kind) {
      case "every":
        return null
      case "weekdays":
        return "on weekdays"
      case "weekends":
        return "on weekends"
      case "dow":
        return `on ${list(d.days.days, (v) => EN_DAYS[v])}`
      case "dom":
        return `on day ${list(d.days.days)} of the month`
      case "both":
        return `on day ${list(d.days.dom)} of the month and on ${list(d.days.dow, (v) => EN_DAYS[v])}`
    }
  })()
  if (d.repeat) {
    const r = d.repeat
    const text =
      r.kind === "minute"
        ? "every minute"
        : r.kind === "minutes"
          ? `every ${r.n} minutes`
          : r.kind === "hourly"
            ? `every hour at :${r.minute}`
            : `every ${r.n} hours at :${r.minute}`
    return `${text}${days ? ` ${days}` : ""}${months}`
  }
  const time = d.times
    ? `at ${d.times.join(", ")}`
    : `${d.minutes ? `at minute ${list(d.minutes)}` : "every minute"}${d.hours ? ` past hour ${list(d.hours)}` : ""}`
  return `${days ?? "every day"} ${time}${months}`
}

function describeTr(d: Description): string {
  const months = d.months
    ? `${list(d.months, (m) => TR_MONTHS[m - 1])} aylarında, `
    : ""
  const days = (() => {
    switch (d.days.kind) {
      case "every":
        return null
      case "weekdays":
        return "hafta içi"
      case "weekends":
        return "hafta sonu"
      case "dow":
        return `${list(d.days.days, (v) => TR_DAYS[v])} günleri`
      case "dom":
        return `ayın ${list(d.days.days)}. günü`
      case "both":
        return `ayın ${list(d.days.dom)}. günü ve ${list(d.days.dow, (v) => TR_DAYS[v])} günleri`
    }
  })()
  if (d.repeat) {
    const r = d.repeat
    const text =
      r.kind === "minute"
        ? "her dakika"
        : r.kind === "minutes"
          ? `${r.n} dakikada bir`
          : r.kind === "hourly"
            ? `her saat başı (dakika ${r.minute})`
            : `${r.n} saatte bir (dakika ${r.minute})`
    return `${months}${days ? `${days} ` : ""}${text}`
  }
  const time = d.times
    ? `saat ${d.times.join(", ")}`
    : `${d.hours ? `saat ${list(d.hours)} içinde ` : ""}${d.minutes ? `dakika ${list(d.minutes)}` : "her dakika"}`
  return `${months}${days ?? "her gün"} ${time}`
}

const capitalize = (s: string) => s.charAt(0).toLocaleUpperCase() + s.slice(1)

export const cronMessages = defineRecordMessages((w) => ({
  en: {
    tab: "Cron",
    title: "Scheduled Commands",
    description: `Run as the ${w.project}'s user in its home directory, on server time.`,
    add: "Add Cron Job",
    empty: {
      title: "No cron jobs yet",
      description: "Run a command on a schedule, e.g. a nightly backup.",
    },
    columns: {
      schedule: "Schedule",
      command: "Command",
      lastRun: "Last Run",
      enabled: "Enabled",
      actions: "Actions",
    },
    never: "Never",
    search: "Search cron jobs",
    filter: {
      on: "Enabled",
      off: "Disabled",
      result: "Last Result",
      failed: "Failed",
    },
    describe: (d: Description) => capitalize(describeEn(d)),
    invalidSchedule: "Not a valid schedule",
    results: {
      success: "Succeeded",
      "exit-code": "Failed",
      timeout: "Timed Out",
      signal: "Killed",
      running: "Running",
    } as Record<string, string>,
    exitCode: (code: number) => `exit ${code}`,
    actions: {
      edit: "Edit",
      run: "Run now",
      runs: "Run history",
      enable: "Enable",
      disable: "Disable",
      remove: "Delete",
      more: "Actions",
    },
    form: {
      createTitle: "New Cron Job",
      editTitle: "Edit Cron Job",
      create: "Add Cron Job",
      scheduleSection: {
        title: "Schedule",
        description: "When the command runs, in the server's time zone.",
      },
      preset: "Repeat",
      presets: {
        everyMinute: "Every Minute",
        every5Minutes: "Every 5 Minutes",
        every15Minutes: "Every 15 Minutes",
        hourly: "Every Hour",
        daily: "Every Day at 03:00",
        weekly: "Every Monday at 03:00",
        monthly: "On the 1st of Every Month",
        custom: "Custom",
      },
      expression: "Cron Expression",
      expressionHint:
        "minute hour day-of-month month day-of-week, or @hourly, @daily, @weekly, @monthly.",
      commandSection: {
        title: "Command",
        description: `Runs with /bin/sh in the ${w.project} home, inside the plan's limits.`,
      },
      command: "Command",
      commandPlaceholder: "php artisan schedule:run",
      timeout: "Timeout (Seconds)",
      timeoutHint: "The run is stopped after this long (max 86400).",
      enabled: "Enabled",
      enabledHint: "Off keeps the job without scheduling it.",
    },
    created: "Cron job added",
    saved: "Cron job saved",
    started: "Cron job started",
    enabledToast: "Cron job enabled",
    disabledToast: "Cron job disabled",
    suspended: `The ${w.project} is suspended: jobs don't run until it is resumed.`,
    runsPeek: {
      title: "Run History",
      refresh: "Refresh",
      empty: "No runs recorded yet.",
      emptyHint:
        "History is read from the systemd journal on the server; jobs run in dev mode are not recorded.",
      duration: "Duration",
      output: "Output",
      noOutput: "No output",
    },
    removeDialog: {
      title: "Delete cron job?",
      description: (command: string) =>
        `"${command}" stops running and its timer is removed.`,
      submit: "Delete Cron Job",
      removed: "Cron job deleted",
    },
  },
  tr: {
    tab: "Cron",
    title: "Zamanlanmış Komutlar",
    description: `${w.Proje} kullanıcısıyla kendi dizininde, sunucu saatine göre çalışır.`,
    add: "Cron Görevi Ekle",
    empty: {
      title: "Henüz cron görevi yok",
      description: "Bir komutu zamanlanmış çalıştır, örneğin gece yedeği.",
    },
    columns: {
      schedule: "Zamanlama",
      command: "Komut",
      lastRun: "Son Çalışma",
      enabled: "Etkin",
      actions: "İşlemler",
    },
    never: "Hiç",
    search: "Cron görevi ara",
    filter: {
      on: "Etkin",
      off: "Devre Dışı",
      result: "Son Sonuç",
      failed: "Hata",
    },
    describe: (d: Description) => capitalize(describeTr(d)),
    invalidSchedule: "Geçerli bir zamanlama değil",
    results: {
      success: "Başarılı",
      "exit-code": "Hata",
      timeout: "Zaman Aşımı",
      signal: "Durduruldu",
      running: "Çalışıyor",
    } as Record<string, string>,
    exitCode: (code: number) => `çıkış ${code}`,
    actions: {
      edit: "Düzenle",
      run: "Şimdi çalıştır",
      runs: "Çalışma geçmişi",
      enable: "Etkinleştir",
      disable: "Devre dışı bırak",
      remove: "Sil",
      more: "İşlemler",
    },
    form: {
      createTitle: "Yeni Cron Görevi",
      editTitle: "Cron Görevini Düzenle",
      create: "Cron Görevi Ekle",
      scheduleSection: {
        title: "Zamanlama",
        description: "Komutun çalışacağı zaman, sunucunun saat diliminde.",
      },
      preset: "Tekrar",
      presets: {
        everyMinute: "Her Dakika",
        every5Minutes: "5 Dakikada Bir",
        every15Minutes: "15 Dakikada Bir",
        hourly: "Her Saat",
        daily: "Her Gün 03:00",
        weekly: "Her Pazartesi 03:00",
        monthly: "Her Ayın 1'i",
        custom: "Özel",
      },
      expression: "Cron İfadesi",
      expressionHint:
        "dakika saat ay-günü ay hafta-günü ya da @hourly, @daily, @weekly, @monthly.",
      commandSection: {
        title: "Komut",
        description: `${w.Proje} dizininde /bin/sh ile, paketin sınırları içinde çalışır.`,
      },
      command: "Komut",
      commandPlaceholder: "php artisan schedule:run",
      timeout: "Zaman Aşımı (Saniye)",
      timeoutHint: "Çalışma bu süreden sonra durdurulur (en fazla 86400).",
      enabled: "Etkin",
      enabledHint: "Kapalıyken görev durur ama silinmez.",
    },
    created: "Cron görevi eklendi",
    saved: "Cron görevi kaydedildi",
    started: "Cron görevi başlatıldı",
    enabledToast: "Cron görevi etkinleştirildi",
    disabledToast: "Cron görevi devre dışı bırakıldı",
    suspended: `${w.Proje} askıda: devam ettirilene kadar görevler çalışmaz.`,
    runsPeek: {
      title: "Çalışma Geçmişi",
      refresh: "Yenile",
      empty: "Henüz kayıtlı çalışma yok.",
      emptyHint:
        "Geçmiş sunucudaki systemd günlüğünden okunur; geliştirme modunda çalışmalar kaydedilmez.",
      duration: "Süre",
      output: "Çıktı",
      noOutput: "Çıktı yok",
    },
    removeDialog: {
      title: "Cron görevi silinsin mi?",
      description: (command: string) =>
        `"${command}" artık çalışmaz ve zamanlayıcısı kaldırılır.`,
      submit: "Cron Görevini Sil",
      removed: "Cron görevi silindi",
    },
  },
}))
