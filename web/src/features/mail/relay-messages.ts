import { defineMessages } from "@/i18n"

export const relayMessages = defineMessages({
  en: {
    tab: "Outbound and logins",
    description:
      "Which outgoing mail leaves through other SMTP servers, and how mail programs may sign in.",
    logins: {
      title: "Client logins",
      description: "How mail programs may sign in to the mailboxes here.",
      legacyTitle:
        "Offer CRAM-MD5 and DIGEST-MD5 logins (old mail clients set to 'encrypted password', like Plesk)",
      legacyHint:
        "Only mailboxes whose password was set since this version can use them.",
      on: "CRAM-MD5 and DIGEST-MD5 logins are offered.",
      off: "CRAM-MD5 and DIGEST-MD5 logins are no longer offered.",
    },
    relays: {
      title: "Outbound relays",
      description:
        "Mail that leaves through another SMTP server (smarthost) with a login instead of going out directly.",
      add: "Add relay",
      importAction: "Import from old server",
      search: "Search relays",
      edit: "Edit",
      remove: "Delete",
      menu: (name: string) => `Actions for ${name}`,
      columns: { name: "Relay", rules: "Rules", tls: "Encryption" },
      rules: {
        recipients: (n: number) =>
          n === 1 ? "1 recipient domain" : `${n} recipient domains`,
        senders: (n: number) =>
          n === 1 ? "1 sending domain" : `${n} sending domains`,
        default: "default",
        none: "No rules",
      },
      tls: {
        encrypt: "STARTTLS required",
        tls: "TLS (465)",
        may: "STARTTLS if offered",
        none: "None",
      } as Record<string, string>,
      empty: {
        title: "No outbound relays",
        description:
          "Mail goes out directly. Add a relay for domains that refuse this server's mail (e.g. hotmail.com) or to send everything through a smarthost.",
      },
      removeDialog: {
        title: (name: string) => `Delete ${name}?`,
        description:
          "Mail that went through this relay goes out directly again.",
        submit: "Delete",
      },
      form: {
        createTitle: "Add outbound relay",
        editTitle: (name: string) => `Edit ${name}`,
        description:
          "An SMTP server this server hands mail to, with the rules for which mail goes there.",
        submit: "Add relay",
        save: "Save",
        name: "Name",
        host: "Host",
        port: "Port",
        tlsLabel: "Encryption",
        username: "Login name",
        password: "Password",
        stored: "Stored (leave empty to keep)",
        loginHint:
          "A login is only sent over TLS: choose STARTTLS required or TLS (465). Leave the name empty for no login.",
        needsTls: "A login needs STARTTLS required or TLS (465).",
        recipients: "Recipient domains",
        recipientsHint:
          "Mail TO these domains leaves through the relay. One domain per line, e.g. hotmail.com.",
        senders: "Sending domains",
        sendersHint:
          "Mail FROM these domains leaves through the relay. One domain per line.",
        isDefault: "Everything else",
        isDefaultHint:
          "All other outgoing mail leaves through this relay too. Only one relay can be the default.",
        duplicate:
          "A relay with this name, or a rule for one of these domains, already exists.",
      },
      importDialog: {
        title: "Import relays from the old server",
        description:
          "Reads the old Plesk server's relay rules (transport maps, SASL logins) over SSH and adds them here.",
        source: "Old server",
        noSources: "Connect the old server under Import first.",
        submit: "Import",
        resultTitle: "Relays imported",
        created: (n: number) => `${n} created`,
        updated: (n: number) => `${n} updated`,
        skipped: (n: number) => `${n} skipped`,
        skippedTitle: "Left out",
        nothing: "The old server has no relay rules.",
        done: "Done",
      },
      toasts: {
        created: (name: string) => `${name} added.`,
        saved: (name: string) => `${name} saved.`,
        removed: (name: string) => `${name} deleted.`,
      },
    },
  },
  tr: {
    tab: "Giden posta ve girişler",
    description:
      "Hangi giden postanın başka SMTP sunucuları üzerinden çıktığı ve posta programlarının nasıl giriş yapabileceği.",
    logins: {
      title: "İstemci girişleri",
      description:
        "Posta programlarının buradaki posta kutularına nasıl giriş yapabileceği.",
      legacyTitle:
        "CRAM-MD5 ve DIGEST-MD5 girişlerini sun (Plesk'teki gibi 'şifreli parola' ayarlı eski posta istemcileri)",
      legacyHint:
        "Yalnızca parolası bu sürümden beri belirlenmiş posta kutuları bunları kullanabilir.",
      on: "CRAM-MD5 ve DIGEST-MD5 girişleri sunuluyor.",
      off: "CRAM-MD5 ve DIGEST-MD5 girişleri artık sunulmuyor.",
    },
    relays: {
      title: "Giden posta röleleri",
      description:
        "Doğrudan gitmek yerine giriş yapılarak başka bir SMTP sunucusu (smarthost) üzerinden çıkan posta.",
      add: "Röle ekle",
      importAction: "Eski sunucudan içe aktar",
      search: "Rölelerde ara",
      edit: "Düzenle",
      remove: "Sil",
      menu: (name: string) => `${name} işlemleri`,
      columns: { name: "Röle", rules: "Kurallar", tls: "Şifreleme" },
      rules: {
        recipients: (n: number) => `${n} alıcı alan adı`,
        senders: (n: number) => `${n} gönderen alan adı`,
        default: "varsayılan",
        none: "Kural yok",
      },
      tls: {
        encrypt: "STARTTLS zorunlu",
        tls: "TLS (465)",
        may: "Sunulursa STARTTLS",
        none: "Yok",
      } as Record<string, string>,
      empty: {
        title: "Giden posta rölesi yok",
        description:
          "Posta doğrudan gider. Bu sunucunun postasını reddeden alan adları (ör. hotmail.com) için ya da her şeyi bir smarthost üzerinden göndermek için röle ekleyin.",
      },
      removeDialog: {
        title: (name: string) => `${name} silinsin mi?`,
        description: "Bu röleden geçen posta yeniden doğrudan gider.",
        submit: "Sil",
      },
      form: {
        createTitle: "Giden posta rölesi ekle",
        editTitle: (name: string) => `Düzenle: ${name}`,
        description:
          "Bu sunucunun postayı teslim ettiği bir SMTP sunucusu ve hangi postanın oraya gideceğinin kuralları.",
        submit: "Röle ekle",
        save: "Kaydet",
        name: "Ad",
        host: "Sunucu",
        port: "Port",
        tlsLabel: "Şifreleme",
        username: "Kullanıcı adı",
        password: "Parola",
        stored: "Kayıtlı (korumak için boş bırakın)",
        loginHint:
          "Giriş bilgisi yalnızca TLS üzerinden gönderilir: STARTTLS zorunlu ya da TLS (465) seçin. Giriş yoksa kullanıcı adını boş bırakın.",
        needsTls: "Giriş için STARTTLS zorunlu ya da TLS (465) gerekir.",
        recipients: "Alıcı alan adları",
        recipientsHint:
          "Bu alan adlarına giden posta röleden çıkar. Her satıra bir alan adı, ör. hotmail.com.",
        senders: "Gönderen alan adları",
        sendersHint:
          "Bu alan adlarından gelen posta röleden çıkar. Her satıra bir alan adı.",
        isDefault: "Diğer her şey",
        isDefaultHint:
          "Diğer tüm giden posta da bu röleden çıkar. Yalnızca bir röle varsayılan olabilir.",
        duplicate:
          "Bu adla bir röle ya da bu alan adlarından biri için bir kural zaten var.",
      },
      importDialog: {
        title: "Röleleri eski sunucudan içe aktar",
        description:
          "Eski Plesk sunucusunun röle kurallarını (transport eşlemeleri, SASL girişleri) SSH ile okur ve buraya ekler.",
        source: "Eski sunucu",
        noSources: "Önce eski sunucuyu İçe aktarma bölümünde bağlayın.",
        submit: "İçe aktar",
        resultTitle: "Röleler içe aktarıldı",
        created: (n: number) => `${n} oluşturuldu`,
        updated: (n: number) => `${n} güncellendi`,
        skipped: (n: number) => `${n} atlandı`,
        skippedTitle: "Dışarıda kalanlar",
        nothing: "Eski sunucuda röle kuralı yok.",
        done: "Tamam",
      },
      toasts: {
        created: (name: string) => `${name} eklendi.`,
        saved: (name: string) => `${name} kaydedildi.`,
        removed: (name: string) => `${name} silindi.`,
      },
    },
  },
})
