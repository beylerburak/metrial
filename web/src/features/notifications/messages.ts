import { defineMessages } from "@/i18n"

export const notificationsMessages = defineMessages({
  en: {
    title: "Notifications",
    unread: (n: number) => `${n} unread`,
    markAllRead: "Mark all read",
    empty: "You're all caught up",
    emptyHint:
      "Expiring subscriptions, failed deployments and provisioning errors show up here.",
    kinds: {
      uptimeDown: (label: string) => `${label} is down`,
      uptimeRecovered: (label: string) => `${label} recovered`,
      monitorFiring: (label: string) => `Alert: ${label}`,
      monitorResolved: (label: string) => `Alert resolved: ${label}`,
      expiring: (label: string, days: number | undefined) =>
        days === 0
          ? `${label} ends today`
          : days === undefined
            ? `${label} ends soon`
            : `${label} ends in ${days} day${days === 1 ? "" : "s"}`,
      expired: (label: string) => `${label} expired and was suspended`,
      backupFailed: (label: string) => `Backup of ${label} failed`,
      planFailed: (label: string) => `Server backup plan ${label} failed`,
      deploymentFailed: (label: string) => `Deployment of ${label} failed`,
      provisionFailed: (label: string) => `Opening ${label} failed`,
      renewFailed: (label: string) => `Certificate renewal of ${label} failed`,
      other: (label: string) => label,
    },
    hints: {
      expiring: "Extend the end date to keep the site online.",
      expired: "Extend the end date to serve it again.",
      deploymentFailed: "Open the subscription to read the deployment log.",
      provisionFailed: "The server change failed; nothing was saved.",
      renewFailed:
        "Check that the domain still points to this server, then renew it from its SSL panel.",
      planFailed: "Open Tools & Settings › Backups to see the run.",
    },
  },
  tr: {
    title: "Bildirimler",
    unread: (n: number) => `${n} okunmamış`,
    markAllRead: "Tümünü okundu say",
    empty: "Her şey yolunda",
    emptyHint:
      "Süresi dolmak üzere olan abonelikler, başarısız dağıtımlar ve kurulum hataları burada görünür.",
    kinds: {
      uptimeDown: (label: string) => `${label} erişilemiyor`,
      uptimeRecovered: (label: string) => `${label} yeniden erişilebilir`,
      monitorFiring: (label: string) => `Alarm: ${label}`,
      monitorResolved: (label: string) => `Alarm sona erdi: ${label}`,
      expiring: (label: string, days: number | undefined) =>
        days === 0
          ? `${label} bugün bitiyor`
          : days === undefined
            ? `${label} yakında bitiyor`
            : `${label} ${days} gün içinde bitiyor`,
      expired: (label: string) => `${label} süresi doldu, askıya alındı`,
      backupFailed: (label: string) => `${label} yedeklemesi başarısız`,
      planFailed: (label: string) =>
        `${label} sunucu yedekleme planı başarısız`,
      deploymentFailed: (label: string) => `${label} dağıtımı başarısız`,
      provisionFailed: (label: string) => `${label} açılamadı`,
      renewFailed: (label: string) => `${label} sertifikası yenilenemedi`,
      other: (label: string) => label,
    },
    hints: {
      expiring: "Siteyi açık tutmak için bitiş tarihini uzat.",
      expired: "Yeniden yayına almak için bitiş tarihini uzat.",
      deploymentFailed: "Dağıtım günlüğünü görmek için aboneliği aç.",
      provisionFailed:
        "Sunucu değişikliği başarısız oldu, hiçbir şey kaydedilmedi.",
      renewFailed:
        "Alan adının hâlâ bu sunucuyu gösterdiğini kontrol et, sonra SSL panelinden yenile.",
      planFailed: "Çalışmayı görmek için Araçlar ve Ayarlar › Yedekler'i aç.",
    },
  },
})
