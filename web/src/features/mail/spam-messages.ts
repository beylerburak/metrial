import { defineMessages } from "@/i18n"

export const spamMessages = defineMessages({
  en: {
    title: "Spam filter",
    description:
      "Incoming mail is scored for spam. Domains and mailboxes can change the server's defaults.",
    off: "Off",
    junkFrom: (score: string) => `Junk from ${score}`,
    markFrom: (score: string) => `Mark from ${score}`,
    rejectFrom: (score: string) => `reject from ${score}`,
    noReject: "never rejected",
    own: "Own settings",
    inheritedServer: "Server default",
    inheritedDomain: "Domain default",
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
      lists: "Allow / block",
      scanned: "Scanned 24 h",
      junked: "Junked",
      rejected: "Rejected",
      mailbox: "Spam filter",
    },
    edit: "Spam settings",
    menu: (name: string) => `Spam filter actions for ${name}`,
    notInstalled: "Spam filtering is not installed on this server.",
    notInstalledAdmin:
      "Settings are saved and apply once rspamd runs on the mail server.",
    openMailServer: "Mail server",
    empty: "No domain has mail yet.",
    saved: "Spam settings saved",
    dialog: {
      titleDomain: (name: string) => `Spam filter for ${name}`,
      titleMailbox: (address: string) => `Spam filter for ${address}`,
      description:
        "Leave a setting on Default to follow the server (for a mailbox: its domain).",
      filter: "Filter",
      action: "Spam goes to",
      junkScore: "Junk score",
      reject: "Reject",
      rejectScore: "Reject score",
      inherit: (value: string) => `Default (${value})`,
      on: "On",
      off: "Off",
      junk: "Junk folder",
      header: "Mark only",
      scoreHint: (value: string) =>
        `Empty: default (${value}). From 0.5 to 999; higher lets more through.`,
      rejectScoreHint: (value: string) => `Empty: default (${value}).`,
      serverOff: "The server's spam filter is off, so this has no effect.",
      none: "none",
      allow: "Always accept from",
      deny: "Always junk from",
      listHint:
        "One per line: name@example.com or example.com (covers subdomains).",
      listPlus: (count: number) => `Plus ${count} from the domain's list.`,
      invalidScore: "Scores go from 0.5 to 999.",
      submit: "Save",
    },
    server: {
      title: "Spam filter",
      description:
        "rspamd scores incoming and outgoing mail. These are the defaults for every domain.",
      status: "Status",
      running: "Running",
      notRunning: "Not answering",
      notInstalled: "Not installed",
      notInstalledLead: "rspamd is not installed.",
      notInstalledHint:
        "Settings are saved and apply once it runs on the mail server.",
      version: (v: string) => `rspamd ${v}`,
      learned: (spam: string, ham: string) =>
        `Learned ${spam} spam, ${ham} ham`,
      enabled: "Filter incoming mail",
      enabledHint: "Score every incoming message for spam.",
      thresholds: "Thresholds",
      change: "Change",
      greylist: "Greylisting",
      greylistHint:
        "Ask unknown senders to retry later; most spam never comes back.",
      greylistNoRedis: "Needs Redis for rspamd, which is not available.",
      stats: "Last 24 hours and 7 days",
      day: "Last 24 hours",
      week: "Last 7 days",
      period: "Period",
      inScanned: "Inbound scanned",
      inJunk: "Junked",
      inReject: "Rejected",
      outScanned: "Outbound scanned",
      outReject: "Outbound rejected",
      dialogTitle: "Spam thresholds",
      dialogDescription:
        "A message scoring at or above the junk score is junked; at or above the reject score it is refused.",
      rejectOn: "Reject high-scoring mail",
      saved: "Spam filter saved",
      on: "Spam filter on",
      off: "Spam filter off",
      greylistOn: "Greylisting on",
      greylistOff: "Greylisting off",
    },
  },
  tr: {
    title: "Spam filtresi",
    description:
      "Gelen postalar spam için puanlanır. Alan adları ve posta kutuları sunucunun varsayılanlarını değiştirebilir.",
    off: "Kapalı",
    junkFrom: (score: string) => `${score} puandan itibaren gereksize`,
    markFrom: (score: string) => `${score} puandan itibaren işaretle`,
    rejectFrom: (score: string) => `${score} puandan itibaren reddet`,
    noReject: "reddedilmez",
    own: "Kendi ayarları",
    inheritedServer: "Sunucu varsayılanı",
    inheritedDomain: "Alan adı varsayılanı",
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
      domain: "Alan adı",
      settings: "Ayarlar",
      lists: "İzin / engel",
      scanned: "Taranan 24 sa",
      junked: "Gereksiz",
      rejected: "Reddedilen",
      mailbox: "Spam filtresi",
    },
    edit: "Spam ayarları",
    menu: (name: string) => `${name} için spam filtresi işlemleri`,
    notInstalled: "Bu sunucuda spam filtresi kurulu değil.",
    notInstalledAdmin:
      "Ayarlar kaydedilir ve posta sunucusunda rspamd çalıştığında uygulanır.",
    openMailServer: "Posta sunucusu",
    empty: "Henüz hiçbir alan adında posta yok.",
    saved: "Spam ayarları kaydedildi",
    dialog: {
      titleDomain: (name: string) => `${name} için spam filtresi`,
      titleMailbox: (address: string) => `${address} için spam filtresi`,
      description:
        "Sunucuyu (posta kutusunda: alan adını) izlemesi için bir ayarı Varsayılan'da bırakın.",
      filter: "Filtre",
      action: "Spam nereye",
      junkScore: "Gereksiz puanı",
      reject: "Reddet",
      rejectScore: "Reddetme puanı",
      inherit: (value: string) => `Varsayılan (${value})`,
      on: "Açık",
      off: "Kapalı",
      junk: "Gereksiz klasörü",
      header: "Yalnızca işaretle",
      scoreHint: (value: string) =>
        `Boş: varsayılan (${value}). 0,5 ile 999 arası; yükseldikçe daha çok posta geçer.`,
      rejectScoreHint: (value: string) => `Boş: varsayılan (${value}).`,
      serverOff: "Sunucunun spam filtresi kapalı, bu ayarın etkisi yok.",
      none: "yok",
      allow: "Her zaman kabul et",
      deny: "Her zaman gereksize at",
      listHint:
        "Satır başına bir tane: ad@ornek.com veya ornek.com (alt alan adlarını da kapsar).",
      listPlus: (count: number) =>
        `Alan adının listesinden ${count} tane daha.`,
      invalidScore: "Puanlar 0,5 ile 999 arasında olmalı.",
      submit: "Kaydet",
    },
    server: {
      title: "Spam filtresi",
      description:
        "rspamd gelen ve giden postaları puanlar. Bunlar her alan adının varsayılanlarıdır.",
      status: "Durum",
      running: "Çalışıyor",
      notRunning: "Yanıt vermiyor",
      notInstalled: "Kurulu değil",
      notInstalledLead: "rspamd kurulu değil.",
      notInstalledHint:
        "Ayarlar kaydedilir ve posta sunucusunda çalıştığında uygulanır.",
      version: (v: string) => `rspamd ${v}`,
      learned: (spam: string, ham: string) =>
        `${spam} spam, ${ham} temiz posta öğrenildi`,
      enabled: "Gelen postayı filtrele",
      enabledHint: "Gelen her postayı spam için puanla.",
      thresholds: "Eşikler",
      change: "Değiştir",
      greylist: "Gri liste",
      greylistHint:
        "Tanınmayan gönderenlerden daha sonra yeniden denemesini iste; spamın çoğu geri gelmez.",
      greylistNoRedis: "rspamd için Redis gerekiyor, ancak kullanılamıyor.",
      stats: "Son 24 saat ve 7 gün",
      day: "Son 24 saat",
      week: "Son 7 gün",
      period: "Dönem",
      inScanned: "Gelen taranan",
      inJunk: "Gereksiz",
      inReject: "Reddedilen",
      outScanned: "Giden taranan",
      outReject: "Giden reddedilen",
      dialogTitle: "Spam eşikleri",
      dialogDescription:
        "Gereksiz puanına ulaşan posta gereksize gider; reddetme puanına ulaşan posta geri çevrilir.",
      rejectOn: "Yüksek puanlı postayı reddet",
      saved: "Spam filtresi kaydedildi",
      on: "Spam filtresi açıldı",
      off: "Spam filtresi kapatıldı",
      greylistOn: "Gri liste açıldı",
      greylistOff: "Gri liste kapatıldı",
    },
  },
})
