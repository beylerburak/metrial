import { defineMessages } from "@/i18n"

import type { Attention } from "./types"

const plural = (n: number, one: string, many: string) =>
  `${n} ${n === 1 ? one : many}`

type Kinds = Record<string, (a: Attention) => string>

const metricNames = {
  en: {
    cpu_percent: "CPU",
    memory_percent: "Memory",
    disk_percent: "Disk",
    http_5xx_percent: "5xx",
    uptime_down_minutes: "Downtime",
  } as Record<string, string>,
  tr: {
    cpu_percent: "CPU",
    memory_percent: "Bellek",
    disk_percent: "Disk",
    http_5xx_percent: "5xx",
    uptime_down_minutes: "Kesinti",
  } as Record<string, string>,
}

const round = (n: number) => Math.round(n * 10) / 10

/** `Alert: CPU 93% (above 80%)`, `Alert: down for 12 min (limit 5 min)`. */
function alertEn(a: Attention): string {
  const m = a.monitor
  if (!m) return "Alert is firing"
  if (m.metric === "uptime_down_minutes") {
    return m.value === null
      ? `Alert: down for ${m.threshold}+ min`
      : `Alert: down for ${round(m.value)} min (limit ${m.threshold} min)`
  }
  const name = metricNames.en[m.metric] ?? m.metric
  return m.value === null
    ? `Alert: ${name} above ${m.threshold}% for ${m.duration_minutes} min`
    : `Alert: ${name} ${round(m.value)}% (above ${m.threshold}%)`
}

function alertTr(a: Attention): string {
  const m = a.monitor
  if (!m) return "Alarm tetiklendi"
  if (m.metric === "uptime_down_minutes") {
    return m.value === null
      ? `Alarm: ${m.threshold}+ dk kesinti`
      : `Alarm: ${round(m.value)} dk kesinti (sınır ${m.threshold} dk)`
  }
  const name = metricNames.tr[m.metric] ?? m.metric
  return m.value === null
    ? `Alarm: ${name} ${m.duration_minutes} dk boyunca %${m.threshold} üstünde`
    : `Alarm: ${name} %${round(m.value)} (sınır %${m.threshold})`
}

export const attentionMessages = defineMessages({
  en: {
    title: "Needs Attention",
    description:
      "Terms, certificates, backups, deployments, disk, uptime, DNS and alerts",
    allClear: "All Clear",
    allClearHint: "Nothing needs your attention right now.",
    critical: "Critical",
    warning: "Warning",
    columns: {
      severity: "Severity",
      type: "Type",
      when: "When",
    },
    kinds: {
      "subscription.expiring": (a) =>
        a.days_left === 0
          ? "Term ends today"
          : `Term ends in ${plural(a.days_left ?? 0, "day", "days")}`,
      "subscription.expired": () => "Term ended, site suspended",
      "certificate.expiring": (a) =>
        `Certificate expires in ${plural(a.days_left ?? 0, "day", "days")}`,
      "certificate.expired": () => "Certificate expired",
      "certificate.renew_failed": () => "Certificate renewal failed",
      "deployment.failed": () => "Last deployment failed",
      "subscription.provision_failed": () => "Provisioning failed",
      "subscription.suspended": () => "Suspended",
      "backup.failed": () => "Last backup failed",
      "disk.near_quota": (a) =>
        (a.percent ?? 0) >= 100
          ? "Disk limit reached"
          : `Disk ${a.percent ?? 0}% of the plan limit`,
      "uptime.down": () => "Site is down",
      "backup.stale": (a) =>
        a.at ? "No backup in the last 7 days" : "Never backed up",
      "dns.not_here": () => "DNS does not point to this server",
      "backup.drill_failed": () => "Last restore test failed",
      "backup.untested": (a) =>
        a.at ? "No passed restore test lately" : "Backups never restore-tested",
      "monitor.firing": alertEn,
    } as Kinds,
    other: "Needs a look",
  },
  tr: {
    title: "İlgilenilmesi Gerekenler",
    description:
      "Süreler, sertifikalar, yedekler, dağıtımlar, disk, erişilebilirlik, DNS ve alarmlar",
    allClear: "Her Şey Yolunda",
    allClearHint: "Şu an ilgilenmen gereken bir şey yok.",
    critical: "Kritik",
    warning: "Uyarı",
    columns: {
      severity: "Önem",
      type: "Tür",
      when: "Zaman",
    },
    kinds: {
      "subscription.expiring": (a) =>
        a.days_left === 0
          ? "Süre bugün bitiyor"
          : `Süre ${a.days_left ?? 0} gün içinde bitiyor`,
      "subscription.expired": () => "Süre doldu, site askıda",
      "certificate.expiring": (a) =>
        `Sertifika ${a.days_left ?? 0} gün içinde bitiyor`,
      "certificate.expired": () => "Sertifikanın süresi doldu",
      "certificate.renew_failed": () => "Sertifika yenilenemedi",
      "deployment.failed": () => "Son dağıtım başarısız",
      "subscription.provision_failed": () => "Kurulum başarısız",
      "subscription.suspended": () => "Askıda",
      "backup.failed": () => "Son yedek başarısız",
      "disk.near_quota": (a) =>
        (a.percent ?? 0) >= 100
          ? "Disk sınırına ulaşıldı"
          : `Disk, paket sınırının %${a.percent ?? 0}'inde`,
      "uptime.down": () => "Site erişilemiyor",
      "backup.stale": (a) =>
        a.at ? "Son 7 günde yedek alınmadı" : "Hiç yedek alınmadı",
      "dns.not_here": () => "DNS bu sunucuyu göstermiyor",
      "backup.drill_failed": () => "Son geri yükleme testi başarısız",
      "backup.untested": (a) =>
        a.at
          ? "Yakın zamanda başarılı geri yükleme testi yok"
          : "Yedekler hiç geri yükleme testinden geçmedi",
      "monitor.firing": alertTr,
    } as Kinds,
    other: "Göz atılmalı",
  },
})
