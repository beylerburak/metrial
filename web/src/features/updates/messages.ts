import { defineMessages } from "@/i18n"

export const updatesMessages = defineMessages({
  en: {
    title: "Updates",
    description: "New versions of metrial and what changed in them.",
    version: (version: string) => `metrial ${version}`,
    built: (date: string) => `built ${date}`,
    upToDate: "Up to Date",
    checked: (when: string) => `Checked ${when}`,
    notChecked: "Not checked yet",
    available: (version: string) => `${version} is available`,
    released: (date: string) => `Released ${date}`,
    checkFailed: "Couldn't check for updates",
    checkNow: "Check Now",
    updateNow: "Update Now",
    updating: (version: string) => `Updating to ${version}…`,
    dailyTitle: "Check for New Versions Daily",
    dailyHelp:
      "Asks metrial.dev once a day. Nothing about this server is sent.",
    projectTitle: "metrial is free and open source",
    projectHelp: "A star on GitHub helps other people find it.",
    star: "Star on GitHub",
    confirmTitle: (version: string) => `Update to ${version}?`,
    confirmText:
      "The panel restarts and is away for about half a minute. Websites, mail and databases keep running. If the new version doesn't start, the current one comes back by itself.",
    failed: (version: string, running: string) =>
      `The update to ${version} didn't work. ${running} is still running.`,
    tryAgain: "Try Again",
    updatedToast: (version: string) => `Updated to ${version}`,
    whatsNew: "What's New",
    badgeNew: "New",
    badgeInstalled: "Installed",
  },
  tr: {
    title: "Güncellemeler",
    description: "metrial'in yeni sürümleri ve bu sürümlerde değişenler.",
    version: (version: string) => `metrial ${version}`,
    built: (date: string) => `${date} derlemesi`,
    upToDate: "Güncel",
    checked: (when: string) => `${when} denetlendi`,
    notChecked: "Henüz denetlenmedi",
    available: (version: string) => `${version} sürümü hazır`,
    released: (date: string) => `Yayın tarihi: ${date}`,
    checkFailed: "Güncellemeler denetlenemedi",
    checkNow: "Şimdi Denetle",
    updateNow: "Şimdi Güncelle",
    updating: (version: string) => `${version} sürümüne güncelleniyor…`,
    dailyTitle: "Yeni Sürümleri Her Gün Denetle",
    dailyHelp:
      "Günde bir kez metrial.dev'e sorulur. Bu sunucuyla ilgili hiçbir bilgi gönderilmez.",
    projectTitle: "metrial ücretsiz ve açık kaynak",
    projectHelp:
      "GitHub'da vereceğin yıldız, başkalarının metrial'i bulmasını kolaylaştırır.",
    star: "GitHub'da Yıldız Ver",
    confirmTitle: (version: string) => `${version} sürümüne güncellensin mi?`,
    confirmText:
      "Panel yeniden başlar ve yaklaşık yarım dakika erişilemez. Web siteleri, e-posta ve veritabanları çalışmayı sürdürür. Yeni sürüm açılmazsa mevcut sürüm kendiliğinden geri gelir.",
    failed: (version: string, running: string) =>
      `${version} sürümüne güncellenemedi. ${running} sürümü çalışmaya devam ediyor.`,
    tryAgain: "Yeniden Dene",
    updatedToast: (version: string) => `${version} sürümüne güncellendi`,
    whatsNew: "Yenilikler",
    badgeNew: "Yeni",
    badgeInstalled: "Kurulu",
  },
})
