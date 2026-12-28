import { defineMessages } from "@/i18n"

export const spamMessages = defineMessages({
  en: {
    title: "Spam Filter",
    description:
      "Incoming mail is scored for spam. Domains and mailboxes can change the server's defaults.",
    off: "Off",
    junkFrom: (score: string) => `Junk from ${score}`,
    markFrom: (score: string) => `Mark from ${score}`,
    rejectFrom: (score: string) => `reject from ${score}`,
    noReject: "Never Rejected",
    own: "Own Settings",
    inheritedServer: "Server Default",
    inheritedDomain: "Domain Default",
    lists: (allow: number, deny: number) =>
      allow === 0 && deny === 0
        ? "—"
        : [
            allow > 0 ? `${allow} allowed` : null,
            deny > 0 ? `${deny} blocked` : null,
          ]
            .filter(Boolean)
            .join(" · "),
    columns: {
      domain: "Domain",
      settings: "Settings",
      lists: "Allow / Block",
      scanned: "Scanned 24 h",
      junked: "Junked",
      rejected: "Rejected",
      mailbox: "Spam Filter",
    },
    edit: "Spam Settings",
    menu: (name: string) => `Spam filter actions for ${name}`,
    notInstalled: "Spam filtering is not installed on this server.",
    notInstalledAdmin:
      "Settings are saved and apply once rspamd runs on the mail server.",
    openMailServer: "Mail Server",
    empty: "No domain has mail yet.",
    saved: "Spam settings saved",
    dialog: {
      titleDomain: (name: string) => `Spam Filter for ${name}`,
      titleMailbox: (address: string) => `Spam Filter for ${address}`,
      description:
        "Leave a setting on Default to follow the server (for a mailbox: its domain).",
      filter: "Filter",
      action: "Spam Goes To",
      junkScore: "Junk Score",
      reject: "Reject",
      rejectScore: "Reject Score",
      inherit: (value: string) => `Default (${value})`,
      on: "On",
      off: "Off",
      junk: "Junk Folder",
      header: "Mark Only",
      scoreHint: (value: string) =>
        `Empty: default (${value}). From 0.5 to 999; higher lets more through.`,
      rejectScoreHint: (value: string) => `Empty: default (${value}).`,
      serverOff: "The server's spam filter is off, so this has no effect.",
      none: "none",
      allow: "Always Accept From",
      deny: "Always Junk From",
      listHint:
        "One per line: name@example.com or example.com (covers subdomains).",
      listPlus: (count: number) => `Plus ${count} from the domain's list.`,
      invalidScore: "Scores go from 0.5 to 999.",
      submit: "Save",
    },
    server: {
      title: "Spam Filter",
      description:
        "rspamd scores incoming and outgoing mail. These are the defaults for every domain.",
      status: "Status",
      running: "Running",
      notRunning: "Not Answering",
      notInstalled: "Not Installed",
      notInstalledLead: "rspamd is not installed.",
      notInstalledHint:
        "Settings are saved and apply once it runs on the mail server.",
      version: (v: string) => `rspamd ${v}`,
      learned: (spam: string, ham: string) =>
        `Learned ${spam} spam, ${ham} ham`,
      enabled: "Filter Incoming Mail",
      enabledHint: "Score every incoming message for spam.",
      thresholds: "Thresholds",
      change: "Change",
      greylist: "Greylisting",
      greylistHint:
        "Ask unknown senders to retry later; most spam never comes back.",
      greylistNoRedis: "Needs Redis for rspamd, which is not available.",
      stats: "Last 24 Hours and 7 Days",
      day: "Last 24 Hours",
      week: "Last 7 Days",
      period: "Period",
      inScanned: "Inbound Scanned",
      inJunk: "Junked",
      inReject: "Rejected",
      outScanned: "Outbound Scanned",
      outReject: "Outbound Rejected",
      dialogTitle: "Spam Thresholds",
      dialogDescription:
        "A message scoring at or above the junk score is junked; at or above the reject score it is refused.",
      rejectOn: "Reject High-Scoring Mail",
      saved: "Spam filter saved",
      on: "Spam Filter On",
      off: "Spam Filter Off",
      greylistOn: "Greylisting On",
      greylistOff: "Greylisting Off",
    },
  },
  tr: {
    title: "Spam Filtresi",
    description:
      "Gelen postalar spam için puanlanır. Alan adları ve posta kutuları sunucunun varsayılanlarını değiştirebilir.",
    off: "Kapalı",
    junkFrom: (score: string) => `${score} puandan itibaren gereksize`,
    markFrom: (score: string) => `${score} puandan itibaren işaretle`,
    rejectFrom: (score: string) => `${score} puandan itibaren reddet`,
    noReject: "Reddedilmez",
    own: "Kendi Ayarları",
    inheritedServer: "Sunucu Varsayılanı",
    inheritedDomain: "Alan Adı Varsayılanı",
    lists: (allow: number, deny: number) =>
      allow === 0 && deny === 0
        ? "—"
        : [
            allow > 0 ? `${allow} izinli` : null,
            deny > 0 ? `${deny} engelli` : null,
          ]
            .filter(Boolean)
            .join(" · "),
    columns: {
      domain: "Alan Adı",
      settings: "Ayarlar",
      lists: "İzin / Engel",
      scanned: "Taranan 24 sa",
      junked: "Gereksiz",
      rejected: "Reddedilen",
      mailbox: "Spam Filtresi",
    },
    edit: "Spam Ayarları",
    menu: (name: string) => `${name} için spam filtresi işlemleri`,
    notInstalled: "Bu sunucuda spam filtresi kurulu değil.",
    notInstalledAdmin:
      "Ayarlar kaydedilir ve posta sunucusunda rspamd çalıştığında uygulanır.",
    openMailServer: "Posta Sunucusu",
    empty: "Henüz hiçbir alan adında posta yok.",
    saved: "Spam ayarları kaydedildi",
    dialog: {
      titleDomain: (name: string) => `${name} İçin Spam Filtresi`,
      titleMailbox: (address: string) => `${address} İçin Spam Filtresi`,
      description:
        "Sunucuyu (posta kutusunda: alan adını) izlemesi için bir ayarı Varsayılan'da bırakın.",
      filter: "Filtre",
      action: "Spam Nereye",
      junkScore: "Gereksiz Puanı",
      reject: "Reddet",
      rejectScore: "Reddetme Puanı",
      inherit: (value: string) => `Varsayılan (${value})`,
      on: "Açık",
      off: "Kapalı",
      junk: "Gereksiz Klasörü",
      header: "Yalnızca İşaretle",
      scoreHint: (value: string) =>
        `Boş: varsayılan (${value}). 0,5 ile 999 arası; yükseldikçe daha çok posta geçer.`,
      rejectScoreHint: (value: string) => `Boş: varsayılan (${value}).`,
      serverOff: "Sunucunun spam filtresi kapalı, bu ayarın etkisi yok.",
      none: "yok",
      allow: "Her Zaman Kabul Et",
      deny: "Her Zaman Gereksize At",
      listHint:
        "Satır başına bir tane: ad@ornek.com veya ornek.com (alt alan adlarını da kapsar).",
      listPlus: (count: number) =>
        `Alan adının listesinden ${count} tane daha.`,
      invalidScore: "Puanlar 0,5 ile 999 arasında olmalı.",
      submit: "Kaydet",
    },
    server: {
      title: "Spam Filtresi",
      description:
        "rspamd gelen ve giden postaları puanlar. Bunlar her alan adının varsayılanlarıdır.",
      status: "Durum",
      running: "Çalışıyor",
      notRunning: "Yanıt Vermiyor",
      notInstalled: "Kurulu Değil",
      notInstalledLead: "rspamd kurulu değil.",
      notInstalledHint:
        "Ayarlar kaydedilir ve posta sunucusunda çalıştığında uygulanır.",
      version: (v: string) => `rspamd ${v}`,
      learned: (spam: string, ham: string) =>
        `${spam} spam, ${ham} temiz posta öğrenildi`,
      enabled: "Gelen Postayı Filtrele",
      enabledHint: "Gelen her postayı spam için puanla.",
      thresholds: "Eşikler",
      change: "Değiştir",
      greylist: "Gri Liste",
      greylistHint:
        "Tanınmayan gönderenlerden daha sonra yeniden denemesini iste; spamın çoğu geri gelmez.",
      greylistNoRedis: "rspamd için Redis gerekiyor, ancak kullanılamıyor.",
      stats: "Son 24 Saat ve 7 Gün",
      day: "Son 24 Saat",
      week: "Son 7 Gün",
      period: "Dönem",
      inScanned: "Gelen Taranan",
      inJunk: "Gereksiz",
      inReject: "Reddedilen",
      outScanned: "Giden Taranan",
      outReject: "Giden Reddedilen",
      dialogTitle: "Spam Eşikleri",
      dialogDescription:
        "Gereksiz puanına ulaşan posta gereksize gider; reddetme puanına ulaşan posta geri çevrilir.",
      rejectOn: "Yüksek Puanlı Postayı Reddet",
      saved: "Spam filtresi kaydedildi",
      on: "Spam Filtresi Açıldı",
      off: "Spam Filtresi Kapatıldı",
      greylistOn: "Gri Liste Açıldı",
      greylistOff: "Gri Liste Kapatıldı",
    },
  },
})
