import { defineMessages } from "@/i18n"

export const preflightMessages = defineMessages({
  en: {
    action: "Pre-Flight",
    title: (domain: string) => `Pre-flight: ${domain}`,
    description: "What moving this domain's mail here will meet.",
    refresh: "Check Again",
    loading:
      "Checking the old server over SSH and IMAP. This can take a few seconds.",
    warningsLead: (n: number) => (n === 1 ? "1 warning" : `${n} warnings`),
    noWarnings: "No warnings.",
    mailboxes: {
      title: "Mailboxes",
      here: "Here",
      plesk: "Plesk Layout",
      legacy: "Ready for CRAM-MD5/DIGEST-MD5",
      source: "On the Old Server",
      unknown: "Unknown",
      sourceValue: (count: number, size: string) => `${count} · ${size}`,
      method: "Copy Method",
      methods: {
        imap: "IMAP (Master User)",
        import: "Import (SSH)",
        staged: "Pre-Copied Maildirs (Staged)",
      } as Record<string, string>,
      legacyOffered: "CRAM-MD5/DIGEST-MD5 Offered",
      yes: "Yes",
      no: "No",
    },
    protocols: {
      title: "Logins on the Old Server",
      description: "The last 14 days of its mail log, for this domain.",
      unknown:
        "Connect an import source to the mail source to see how clients log in.",
      empty: "No logins in the log.",
      columns: {
        protocol: "Protocol",
        method: "Method",
        transport: "Transport",
        origin: "Origin",
        logins: "Logins",
        users: "Users",
      },
      transports: {
        tls: "TLS",
        plaintext: "Plain Text",
        unknown: "Unknown",
      } as Record<string, string>,
      origins: { client: "Client", local: "Webmail (Local)" } as Record<
        string,
        string
      >,
    },
    relays: {
      title: "Relays",
      description:
        "The old server's relay rules and whether a relay here covers them.",
      empty: "The old server sends everything directly.",
      columns: {
        rule: "Rule",
        relay: "Relay There",
        status: "Here",
      },
      kinds: { recipient: "To", default: "Everything else" } as Record<
        string,
        string
      >,
      login: "With Login",
      covered: "Covered",
      missing: "Not Covered",
      here: (names: string) => `Relays here: ${names}`,
      noneHere: "No relays here yet.",
    },
    dns: {
      title: "DNS Changes",
      description:
        "Keep means an old record that must stay until the old server is gone.",
      empty: "Nothing to change.",
      columns: {
        type: "Type",
        name: "Name",
        current: "Current",
        wanted: "Wanted",
        action: "Action",
      },
      actions: {
        ok: "OK",
        change: "Change",
        add: "Add",
        keep: "Keep",
      } as Record<string, string>,
      none: "—",
      copy: "Copy the Wanted Value",
      copied: "Copied",
    },
    sync: {
      title: "Dry Run of the Copy",
      description: "Per mailbox; click one for its folders.",
      empty:
        "No dry run: it needs the IMAP copy method with a master user and mailboxes here.",
      columns: {
        address: "Mailbox",
        toCopy: "To Copy",
        uidvalidity: "UIDVALIDITY Changes",
        status: "Status",
      },
      ok: "OK",
      failed: "Failed",
      folders: (address: string) => `Folders of ${address}`,
      folderColumns: {
        name: "Folder",
        source: "Old Server",
        here: "Here",
        uidvalidity: "UIDVALIDITY",
      },
      missing: "missing",
      noFolders: "No folders.",
      messages: (n: number) => `${n} messages`,
      same: "Same",
      differs: "Differs",
    },
  },
  tr: {
    action: "Ön Kontrol",
    title: (domain: string) => `Ön kontrol: ${domain}`,
    description: "Bu alan adının postasını buraya taşırken karşılaşılacaklar.",
    refresh: "Yeniden Kontrol Et",
    loading:
      "Eski sunucu SSH ve IMAP ile kontrol ediliyor. Bu birkaç saniye sürebilir.",
    warningsLead: (n: number) => `${n} uyarı`,
    noWarnings: "Uyarı yok.",
    mailboxes: {
      title: "Posta Kutuları",
      here: "Burada",
      plesk: "Plesk Düzeninde",
      legacy: "CRAM-MD5/DIGEST-MD5 İçin Hazır",
      source: "Eski Sunucuda",
      unknown: "Bilinmiyor",
      sourceValue: (count: number, size: string) => `${count} · ${size}`,
      method: "Kopyalama Yöntemi",
      methods: {
        imap: "IMAP (Ana Kullanıcı)",
        import: "İçe Aktarma (SSH)",
        staged: "Önceden Kopyalanmış Maildir'ler",
      } as Record<string, string>,
      legacyOffered: "CRAM-MD5/DIGEST-MD5 Sunuluyor",
      yes: "Evet",
      no: "Hayır",
    },
    protocols: {
      title: "Eski Sunucudaki Girişler",
      description: "Bu alan adı için posta günlüğünün son 14 günü.",
      unknown:
        "İstemcilerin nasıl giriş yaptığını görmek için posta kaynağına bir içe aktarma kaynağı bağlayın.",
      empty: "Günlükte giriş yok.",
      columns: {
        protocol: "Protokol",
        method: "Yöntem",
        transport: "Aktarım",
        origin: "Kaynak",
        logins: "Giriş",
        users: "Kullanıcı",
      },
      transports: {
        tls: "TLS",
        plaintext: "Düz Metin",
        unknown: "Bilinmiyor",
      } as Record<string, string>,
      origins: { client: "İstemci", local: "Web Posta (Yerel)" } as Record<
        string,
        string
      >,
    },
    relays: {
      title: "Röleler",
      description:
        "Eski sunucunun röle kuralları ve buradaki bir rölenin bunları karşılayıp karşılamadığı.",
      empty: "Eski sunucu her şeyi doğrudan gönderiyor.",
      columns: {
        rule: "Kural",
        relay: "Oradaki Röle",
        status: "Burada",
      },
      kinds: { recipient: "Alıcı", default: "Diğer her şey" } as Record<
        string,
        string
      >,
      login: "Girişli",
      covered: "Karşılanıyor",
      missing: "Karşılanmıyor",
      here: (names: string) => `Buradaki röleler: ${names}`,
      noneHere: "Burada henüz röle yok.",
    },
    dns: {
      title: "DNS Değişiklikleri",
      description:
        "Koru, eski sunucu kapanana kadar kalması gereken eski bir kayıt demektir.",
      empty: "Değiştirilecek bir şey yok.",
      columns: {
        type: "Tür",
        name: "Ad",
        current: "Şu An",
        wanted: "Olması Gereken",
        action: "İşlem",
      },
      actions: {
        ok: "Tamam",
        change: "Değiştir",
        add: "Ekle",
        keep: "Koru",
      } as Record<string, string>,
      none: "—",
      copy: "Olması Gereken Değeri Kopyala",
      copied: "Kopyalandı",
    },
    sync: {
      title: "Kopyalamanın Deneme Çalışması",
      description: "Posta kutusu başına; klasörleri için birine tıklayın.",
      empty:
        "Deneme çalışması yok: ana kullanıcılı IMAP kopyalama yöntemi ve burada posta kutuları gerekir.",
      columns: {
        address: "Posta Kutusu",
        toCopy: "Kopyalanacak",
        uidvalidity: "UIDVALIDITY Değişimi",
        status: "Durum",
      },
      ok: "Tamam",
      failed: "Başarısız",
      folders: (address: string) => `${address} klasörleri`,
      folderColumns: {
        name: "Klasör",
        source: "Eski Sunucu",
        here: "Burada",
        uidvalidity: "UIDVALIDITY",
      },
      missing: "yok",
      noFolders: "Klasör yok.",
      messages: (n: number) => `${n} ileti`,
      same: "Aynı",
      differs: "Farklı",
    },
  },
})
