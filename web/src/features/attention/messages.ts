import { defineMessages } from "@/i18n"

import type { Attention } from "./types"

const plural = (n: number, one: string, many: string) =>
  `${n} ${n === 1 ? one : many}`

type Kinds = Record<string, (a: Attention) => string>

export const attentionMessages = defineMessages({
  en: {
    title: "Needs attention",
    description:
      "Terms, certificates, backups, deployments, disk, uptime and DNS",
    allClear: "All clear",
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
    } as Kinds,
    other: "Needs a look",
  },
  tr: {
    title: "İlgilenilmesi gerekenler",
    description:
      "Süreler, sertifikalar, yedekler, dağıtımlar, disk, erişilebilirlik ve DNS",
    allClear: "Her şey yolunda",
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
    } as Kinds,
    other: "Göz atılmalı",
  },
})
