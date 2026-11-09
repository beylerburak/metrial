import { defineMessages } from "@/i18n"

export const preflightMessages = defineMessages({
  en: {
    action: "Pre-flight",
    title: (domain: string) => `Pre-flight: ${domain}`,
    description: "What moving this domain's mail here will meet.",
    refresh: "Check again",
    loading:
      "Checking the old server over SSH and IMAP. This can take a few seconds.",
    warningsLead: (n: number) => (n === 1 ? "1 warning" : `${n} warnings`),
    noWarnings: "No warnings.",
    mailboxes: {
      title: "Mailboxes",
      here: "Here",
      plesk: "Plesk layout",
      legacy: "Ready for CRAM-MD5/DIGEST-MD5",
      source: "On the old server",
      unknown: "Unknown",
      sourceValue: (count: number, size: string) => `${count} · ${size}`,
      method: "Copy method",
      methods: {
        imap: "IMAP (master user)",
        import: "Import (SSH)",
        staged: "Pre-copied maildirs (staged)",
      } as Record<string, string>,
      legacyOffered: "CRAM-MD5/DIGEST-MD5 offered",
      yes: "Yes",
      no: "No",
    },
    protocols: {
      title: "Logins on the old server",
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
        plaintext: "Plain text",
        unknown: "Unknown",
      } as Record<string, string>,
      origins: { client: "Client", local: "Webmail (local)" } as Record<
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
        relay: "Relay there",
        status: "Here",
      },
      kinds: { recipient: "To", default: "Everything else" } as Record<
        string,
        string
      >,
      login: "with login",
      covered: "Covered",
      missing: "Not covered",
      here: (names: string) => `Relays here: ${names}`,
      noneHere: "No relays here yet.",
    },
    dns: {
      title: "DNS changes",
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
      copy: "Copy the wanted value",
      copied: "Copied",
    },
    sync: {
      title: "Dry run of the copy",
      description: "Per mailbox; click one for its folders.",
      empty:
        "No dry run: it needs the IMAP copy method with a master user and mailboxes here.",
      columns: {
        address: "Mailbox",
        toCopy: "To copy",
        uidvalidity: "UIDVALIDITY changes",
        status: "Status",
      },
      ok: "OK",
      failed: "Failed",
      folders: (address: string) => `Folders of ${address}`,
      folderColumns: {
        name: "Folder",
        source: "Old server",
        here: "Here",
        uidvalidity: "UIDVALIDITY",
      },
      missing: "missing",
      noFolders: "No folders.",
      messages: (n: number) => `${n} messages`,
      same: "same",
      differs: "differs",
    },
  },
  tr: {
    action: "Ön kontrol",
    title: (domain: string) => `Ön kontrol: ${domain}`,
    description: "Bu alan adının postasını buraya taşırken karşılaşılacaklar.",
    refresh: "Yeniden kontrol et",
    loading:
      "Eski sunucu SSH ve IMAP ile kontrol ediliyor. Bu birkaç saniye sürebilir.",
    warningsLead: (n: number) => `${n} uyarı`,
    noWarnings: "Uyarı yok.",
    mailboxes: {
      title: "Posta kutuları",
      here: "Burada",
      plesk: "Plesk düzeninde",
      legacy: "CRAM-MD5/DIGEST-MD5 için hazır",
      source: "Eski sunucuda",
      unknown: "Bilinmiyor",
      sourceValue: (count: number, size: string) => `${count} · ${size}`,
      method: "Kopyalama yöntemi",
      methods: {
        imap: "IMAP (ana kullanıcı)",
        import: "İçe aktarma (SSH)",
        staged: "Önceden kopyalanmış maildir'ler",
      } as Record<string, string>,
      legacyOffered: "CRAM-MD5/DIGEST-MD5 sunuluyor",
      yes: "Evet",
      no: "Hayır",
    },
    protocols: {
      title: "Eski sunucudaki girişler",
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
        plaintext: "Düz metin",
        unknown: "Bilinmiyor",
      } as Record<string, string>,
      origins: { client: "İstemci", local: "Web posta (yerel)" } as Record<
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
        relay: "Oradaki röle",
        status: "Burada",
      },
      kinds: { recipient: "Alıcı", default: "Diğer her şey" } as Record<
        string,
        string
      >,
      login: "girişli",
      covered: "Karşılanıyor",
      missing: "Karşılanmıyor",
      here: (names: string) => `Buradaki röleler: ${names}`,
      noneHere: "Burada henüz röle yok.",
    },
    dns: {
      title: "DNS değişiklikleri",
      description:
        "Koru, eski sunucu kapanana kadar kalması gereken eski bir kayıt demektir.",
      empty: "Değiştirilecek bir şey yok.",
      columns: {
        type: "Tür",
        name: "Ad",
        current: "Şu an",
        wanted: "Olması gereken",
        action: "İşlem",
      },
      actions: {
        ok: "Tamam",
        change: "Değiştir",
        add: "Ekle",
        keep: "Koru",
      } as Record<string, string>,
      none: "—",
      copy: "Olması gereken değeri kopyala",
      copied: "Kopyalandı",
    },
    sync: {
      title: "Kopyalamanın deneme çalışması",
      description: "Posta kutusu başına; klasörleri için birine tıklayın.",
      empty:
        "Deneme çalışması yok: ana kullanıcılı IMAP kopyalama yöntemi ve burada posta kutuları gerekir.",
      columns: {
        address: "Posta kutusu",
        toCopy: "Kopyalanacak",
        uidvalidity: "UIDVALIDITY değişimi",
        status: "Durum",
      },
      ok: "Tamam",
      failed: "Başarısız",
      folders: (address: string) => `${address} klasörleri`,
      folderColumns: {
        name: "Klasör",
        source: "Eski sunucu",
        here: "Burada",
        uidvalidity: "UIDVALIDITY",
      },
      missing: "yok",
      noFolders: "Klasör yok.",
      messages: (n: number) => `${n} ileti`,
      same: "aynı",
      differs: "farklı",
    },
  },
})
