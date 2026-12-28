import { defineMessages } from "@/i18n"

import type { MonitorMetric } from "./types"

type Metrics = Record<MonitorMetric, string>

/** Short metric names, used in a condition (`CPU above 80% for 10 min`). */
const alertsNames = {
  en: {
    cpu_percent: "CPU",
    memory_percent: "Memory",
    disk_percent: "Disk",
    http_5xx_percent: "5xx",
    uptime_down_minutes: "Downtime",
  } satisfies Metrics,
  tr: {
    cpu_percent: "CPU",
    memory_percent: "Bellek",
    disk_percent: "Disk",
    http_5xx_percent: "5xx",
    uptime_down_minutes: "Kesinti",
  } satisfies Metrics,
}

/** Alerts of a subscription (Monitoring tab): threshold monitors that notify the channels. */
export const alertsMessages = defineMessages({
  en: {
    tab: "Alerts",
    title: "Alerts",
    description:
      "Get a notification when a value stays above a limit for a while, and another when it is back to normal.",
    add: "Add Alert",
    search: "Search alerts…",
    columns: {
      condition: "Condition",
      state: "State",
      value: "Last Value",
      enabled: "Enabled",
    },
    metricNames: {
      cpu_percent: "CPU Usage",
      memory_percent: "Memory Usage",
      disk_percent: "Disk Usage",
      http_5xx_percent: "Server Errors (5xx)",
      uptime_down_minutes: "Downtime",
    } satisfies Metrics,
    metricHints: {
      cpu_percent:
        "Average CPU over the duration, as a share of the plan's CPU.",
      memory_percent:
        "Average memory over the duration, as a share of the plan's memory.",
      disk_percent:
        "Disk use as a share of the plan's disk, measured about every 15 minutes.",
      http_5xx_percent:
        "Share of requests answered with a 5xx error, across all domains. Needs at least 20 requests.",
      uptime_down_minutes:
        "How long the main domain has been down in a row. Needs uptime checks on the domain.",
    } satisfies Metrics,
    condition: (metric: MonitorMetric, threshold: number, minutes: number) =>
      `${alertsNames.en[metric]} above ${threshold}${
        metric === "uptime_down_minutes" ? " min" : "%"
      } for ${minutes} min`,
    state: {
      ok: "OK",
      firing: "Firing",
      no_data: "No Data",
    },
    since: (time: string) => `since ${time}`,
    noValue: "—",
    empty: {
      title: "No alerts yet",
      description:
        "Add one to hear about high CPU, full disks or server errors before your customers do.",
    },
    actions: { more: "More", edit: "Edit", remove: "Delete" },
    form: {
      createTitle: "Add Alert",
      editTitle: "Edit Alert",
      description: "Alerts are checked every minute.",
      metric: "Watch",
      threshold: "Alert Above",
      duration: "For",
      durationOption: (minutes: number) => `${minutes} minutes`,
      enabled: "Enabled",
      enabledHint: "Turn it off to keep the alert without checking it.",
      submit: "Add Alert",
      save: "Save",
      unitPercent: "%",
      unitMinutes: "min",
    },
    removeDialog: {
      title: "Delete alert?",
      description: (condition: string) =>
        `"${condition}" will stop being checked. This cannot be undone.`,
      submit: "Delete",
    },
    created: "Alert added",
    saved: "Alert saved",
    removed: "Alert deleted",
    footnoteBefore: "Alerts are sent to the notification channels in ",
    footnoteLink: "Tools & Settings › Notifications",
    footnoteAfter: ".",
    noChannel: {
      lead: "No notification channel is enabled.",
      text: "Alerts only show in the bell until you add one.",
      action: "Open Notifications",
    },
  },
  tr: {
    tab: "Alarmlar",
    title: "Alarmlar",
    description:
      "Bir değer bir süre sınırın üstünde kalırsa bildirim al, normale dönünce bir bildirim daha al.",
    add: "Alarm Ekle",
    search: "Alarmlarda ara…",
    columns: {
      condition: "Koşul",
      state: "Durum",
      value: "Son Değer",
      enabled: "Açık",
    },
    metricNames: {
      cpu_percent: "CPU Kullanımı",
      memory_percent: "Bellek Kullanımı",
      disk_percent: "Disk Kullanımı",
      http_5xx_percent: "Sunucu Hataları (5xx)",
      uptime_down_minutes: "Kesinti Süresi",
    } satisfies Metrics,
    metricHints: {
      cpu_percent: "Süre boyunca ortalama CPU, planın CPU'suna oranla.",
      memory_percent: "Süre boyunca ortalama bellek, planın belleğine oranla.",
      disk_percent:
        "Disk kullanımı, planın diskine oranla; yaklaşık 15 dakikada bir ölçülür.",
      http_5xx_percent:
        "Tüm alan adlarında 5xx hatasıyla yanıtlanan isteklerin oranı. En az 20 istek gerekir.",
      uptime_down_minutes:
        "Ana alan adının art arda kesinti süresi. Alan adında erişilebilirlik kontrolü gerekir.",
    } satisfies Metrics,
    condition: (metric: MonitorMetric, threshold: number, minutes: number) =>
      `${alertsNames.tr[metric]} ${
        metric === "uptime_down_minutes" ? `${threshold} dk` : `%${threshold}`
      } üzerinde, ${minutes} dk`,
    state: {
      ok: "Normal",
      firing: "Alarm Veriyor",
      no_data: "Veri Yok",
    },
    since: (time: string) => `${time} itibarıyla`,
    noValue: "—",
    empty: {
      title: "Henüz alarm yok",
      description:
        "Yüksek CPU, dolan disk veya sunucu hatalarını müşterilerinden önce öğrenmek için bir tane ekle.",
    },
    actions: { more: "Daha fazla", edit: "Düzenle", remove: "Sil" },
    form: {
      createTitle: "Alarm Ekle",
      editTitle: "Alarmı Düzenle",
      description: "Alarmlar dakikada bir kontrol edilir.",
      metric: "İzle",
      threshold: "Şunun Üstünde Alarm Ver",
      duration: "Süre",
      durationOption: (minutes: number) => `${minutes} dakika`,
      enabled: "Açık",
      enabledHint: "Kapatırsan alarm silinmez ama kontrol edilmez.",
      submit: "Alarm Ekle",
      save: "Kaydet",
      unitPercent: "%",
      unitMinutes: "dk",
    },
    removeDialog: {
      title: "Alarm silinsin mi?",
      description: (condition: string) =>
        `"${condition}" artık kontrol edilmeyecek. Bu geri alınamaz.`,
      submit: "Sil",
    },
    created: "Alarm eklendi",
    saved: "Alarm kaydedildi",
    removed: "Alarm silindi",
    footnoteBefore: "Alarmlar ",
    footnoteLink: "Araçlar ve Ayarlar › Bildirimler",
    footnoteAfter: " sayfasındaki bildirim kanallarına gönderilir.",
    noChannel: {
      lead: "Hiçbir bildirim kanalı açık değil.",
      text: "Bir kanal ekleyene kadar alarmlar yalnızca zilde görünür.",
      action: "Bildirimleri Aç",
    },
  },
})
