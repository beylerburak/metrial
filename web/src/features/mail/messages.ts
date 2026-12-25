import { defineMessages } from "@/i18n"

export const mailMessages = defineMessages({
  en: {
    tab: "Mail",
    pageTitle: "Mail",
    pageDescription: "Mailboxes across all subscriptions.",
    serverOffTitle: "Mail is not active on this server.",
    serverOff:
      "Set METRIAL_MAIL=1 (see docs/mail.md). Changes are saved and rendered, but no mail is delivered.",
    serverOffAdmin:
      "Changes are saved, but no mail is delivered until the mail server is set up.",
    serverOffCustomer: "Mail is not available on this server yet.",
    openMailServer: "Mail server",
    suspendedTitle: "This subscription is suspended.",
    suspended:
      "Incoming mail is deferred with a temporary failure and mailbox logins are refused.",
    domains: {
      title: "Mail domains",
      columns: {
        domain: "Domain",
        status: "Mail",
        mailboxes: "Mailboxes",
        catchAll: "Catch-all",
        actions: "Actions",
      },
      status: {
        on: "On",
        off: "Off",
        none: "Not set up",
        unsupported: "Not available",
      },
      enable: "Turn on mail",
      disable: "Turn off mail",
      dns: "DNS records",
      catchAll: "Catch-all",
      dkim: "New DKIM key",
      remove: "Remove mail",
      menu: (name: string) => `Mail actions for ${name}`,
      noCatchAll: "-",
      summary: (mailboxes: number, catchAll: string[]) =>
        `${mailboxes} ${mailboxes === 1 ? "mailbox" : "mailboxes"}${
          catchAll.length > 0 ? ` · Catch-all: ${catchAll.join(", ")}` : ""
        }`,
      summaryOff: "Mail is off for this domain.",
      summaryNone: "Mail is not set up for this domain.",
      summaryUnsupported: "Mail is not available for this domain.",
      switchLabel: (name: string) => `Mail for ${name}`,
      adminOnly: "Only an admin can turn mail off.",
      dnsBadge: {
        ok: "DNS published",
        partial: "DNS partly set",
        mismatch: "DNS differs",
        missing: "DNS needed",
        checking: "Checking DNS",
        failed: "DNS unknown",
      },
      dnsHint: {
        ok: "Every required mail record is published. Click to see them.",
        partial:
          "Some required mail records are missing. Click to see which to publish.",
        mismatch:
          "Some records point somewhere else. Click to compare and fix them.",
        missing:
          "Publish the mail records at the domain's DNS provider. Click to see them.",
        checking: "Looking up the domain's mail records...",
        failed: "The DNS lookup failed. Click to try again.",
      },
      offShort: "Mail off",
      noneShort: "Mail not set up",
      unsupportedShort: "Mail not available",
      webmail: {
        column: "Webmail",
        open: "Open webmail",
        label: (name: string) => `Open webmail for ${name}`,
        noCertificate: (host: string) =>
          `No certificate for ${host} yet: issue or renew the domain's certificate.`,
        noHttps: "Webmail without HTTPS",
        opening: (address: string) => `Opening webmail for ${address}...`,
        loginAs: "Log in as",
        loginPage: (name: string) => `${name} login page`,
        fallback: (reason: string) =>
          `Opened the webmail login page instead: ${reason}`,
      },
    },
    mailboxes: {
      title: "Mailboxes",
      description: (used: number, max: number) =>
        `${used} of ${max} mailboxes used`,
      usage: (used: string, disk: string) => `mail uses ${used} of ${disk}`,
      unlimitedDisk: "unlimited disk",
      diskFull:
        "The subscription's disk is full: no new mailbox can be added, and unlimited mailboxes cannot store more mail.",
      add: "Create mailbox",
      footnote: (used: number, max: number, usage: string) =>
        max > 0
          ? `${used} of ${max} mailboxes · ${usage}`
          : `${used} ${used === 1 ? "mailbox" : "mailboxes"} (unlimited) · ${usage}`,
      clientSettings: "Mail client settings",
      emptyHero: {
        title: "No mailboxes yet",
        description:
          "Create a mailbox to send and receive mail at your own domain.",
      },
      limitReached: "The plan's mailbox limit is reached.",
      noDomain: "Turn on mail for a domain first.",
      empty: "No mailboxes yet.",
      search: "Search mailboxes",
      filter: {
        domain: "Domain",
        autoreply: "Auto-reply",
        quota: "Quota",
        usage: "Usage",
        quotaUnlimited: "Unlimited",
        quotaLimited: "Limited",
        usageOk: "Under 75%",
        usageHigh: "75% or more",
        usageFull: "90% or more",
      },
      columns: {
        address: "Address",
        subscription: "Subscription",
        usage: "Usage",
        autoreply: "Auto-reply",
        created: "Created",
        actions: "Actions",
      },
      unlimited: "Unlimited",
      noMail: "No mail yet",
      of: (used: string, quota: string) => `${used} / ${quota}`,
      usedUnlimited: (used: string) => `${used} · unlimited`,
      autoreplyOn: "On",
      autoreplyOff: "Off",
      menu: (address: string) => `Actions for ${address}`,
      quota: "Change quota",
      autoreply: "Auto-reply",
      forward: "Forwarding",
      password: "Change password",
      webmail: "Open webmail",
      remove: "Delete",
    },
    aliases: {
      title: "Aliases and forwarders",
      description:
        "Addresses that deliver to one or more mailboxes or outside addresses.",
      add: "Create alias",
      empty: "No aliases yet.",
      search: "Search aliases",
      filterDomain: "Domain",
      emptyHero: {
        title: "No aliases yet",
        description:
          "Create an alias to forward an address to one or more mailboxes or outside addresses.",
      },
      columns: {
        address: "Alias",
        targets: "Delivers to",
        created: "Created",
        actions: "Actions",
      },
      menu: (address: string) => `Actions for ${address}`,
      edit: "Edit targets",
      remove: "Delete",
    },
    client: {
      title: "Mail client settings",
      description:
        "Use the full address as user name and the mailbox password.",
      server: "Server",
      imap: "IMAP (incoming)",
      pop3: "POP3 (incoming)",
      smtp: "SMTP (outgoing)",
      username: "User name",
      usernameValue: "The full email address",
      ssl: "SSL/TLS",
      starttls: "STARTTLS",
      port: (port: number, security: string) => `Port ${port}, ${security}`,
      webmail:
        "Webmail is not available on this server. An admin can add it by running the installer again with --mail.",
      webmailAvailable:
        "Webmail (Roundcube) runs at webmail.<your domain>; open it with the Open webmail button.",
    },
    dns: {
      title: "DNS records",
      description: "Publish these records at the domain's DNS provider.",
      recheck: "Check again",
      checking: "Checking...",
      columns: {
        type: "Type",
        name: "Name",
        value: "Value",
        status: "Status",
      },
      purposes: {
        mx: "Mail server",
        host: "Mail host address",
        spf: "SPF",
        dkim: "DKIM",
        dmarc: "DMARC",
        client: "Client autoconfiguration (optional)",
        webmail: "Webmail address (optional)",
      },
      status: {
        ok: "OK",
        partial: "Partly set",
        mismatch: "Different",
        missing: "Missing",
        error: "Lookup failed",
        pending: "Needs the mail host name",
      },
      setHostname:
        "Set the mail host name first (Tools & Settings › Mail server).",
      optional: "Optional",
      found: (values: string) => `Now: ${values}`,
      reason: "Why",
      differs: "What differs",
      moreDiffers: (n: number) => `and ${n} more`,
      copy: "Copy value",
      copied: "Copied",
    },
    createMailbox: {
      title: "Add mailbox",
      description:
        "Leave the password empty to generate one; it is shown once.",
      domain: "Domain",
      address: "Address",
      quota: "Quota (MB)",
      quotaHint: (disk: string) =>
        `0 = unlimited: no limit of its own, it shares the subscription's disk (${disk}). A quota can be at most ${disk}.`,
      quotaUnlimited: "0 = unlimited.",
      password: "Password",
      passwordHint: "8 to 128 characters. Empty: generate a password.",
      submit: "Create mailbox",
    },
    firstRun: {
      title: "Mail is off",
      description:
        "Turn on mail for a domain to create mailboxes, aliases and forwarders.",
      enable: (name: string) => `Turn on mail for ${name}`,
      none: "None of this subscription's domains can have mail.",
    },
    editMailbox: {
      title: "Change quota",
      autoreplyTitle: "Auto-reply",
      quota: "Quota (MB)",
      quotaHint:
        "0 = unlimited: no limit of its own, it shares the subscription's disk when the plan has a disk limit.",
      autoreply: "Auto-reply",
      autoreplyHint: "Answers each sender at most once a day while it is on.",
      subject: "Subject",
      body: "Text",
      until: "Last day (optional)",
      forwardTitle: "Forwarding",
      forwardTo: "Forward a copy to",
      forwardToHint:
        "Local or external addresses, one per line or separated by commas. Leave empty to turn forwarding off.",
      forwardKeepCopy: "Keep a copy in this mailbox",
      forwardKeepCopyHint:
        "Off: only the addresses above get the mail. The mailbox itself receives nothing, so its auto-reply does not run.",
      submit: "Save",
    },
    password: {
      title: "Change password",
      description: (address: string) =>
        `Sets a new password for ${address}. Mail clients using the old one must be updated.`,
      password: "New password",
      hint: "Empty: generate a password.",
      submit: "Change password",
    },
    credentials: {
      title: "Mailbox password",
      description:
        "Copy the password now. It is not stored and cannot be shown again.",
      address: "Address",
      password: "Password",
      copy: "Copy",
      copied: "Copied",
      done: "Done",
    },
    alias: {
      createTitle: "Add alias",
      editTitle: "Edit alias",
      description: "Mail to the alias is delivered to every target address.",
      domain: "Domain",
      address: "Alias address",
      targets: "Deliver to",
      targetsHint: "One address per line or separated by commas.",
      submit: "Save alias",
    },
    catchAll: {
      title: "Catch-all",
      description: (name: string) =>
        `Where mail for unknown addresses of ${name} goes. Leave empty to reject it.`,
      targets: "Deliver to",
      submit: "Save",
    },
    dkim: {
      title: "New DKIM key",
      description: (name: string) =>
        `Creates a new key for ${name} under a new selector. Publish the new DKIM record right away; mail is signed with the new key from now on.`,
      submit: "Create key",
    },
    disable: {
      title: "Turn off mail",
      description: (name: string) =>
        `The server stops accepting mail for ${name} and mailbox logins stop. Mailboxes, aliases and stored mail are kept.`,
      submit: "Turn off",
    },
    removeMail: {
      title: "Remove mail",
      description: (name: string) => `Removes mail from ${name} for good.`,
      consequences: [
        "Every mailbox of the domain and all stored mail",
        "Every alias and the catch-all",
        "The DKIM key",
      ],
      confirm: (name: string) => `Type ${name} to confirm`,
      submit: "Remove mail",
    },
    removeMailbox: {
      title: "Delete mailbox",
      description: (address: string) => `${address} is deleted for good.`,
      consequences: [
        "All mail stored in the mailbox",
        "Its password and auto-reply",
      ],
      confirm: (address: string) => `Type ${address} to confirm`,
      submit: "Delete mailbox",
    },
    removeAlias: {
      title: "Delete alias",
      description: (address: string) =>
        `Mail to ${address} is rejected afterwards (unless a catch-all takes it).`,
      submit: "Delete alias",
    },
    toasts: {
      enabled: (name: string) => `Mail is on for ${name}`,
      disabled: (name: string) => `Mail is off for ${name}`,
      removed: (name: string) => `Mail removed from ${name}`,
      saved: "Saved",
      dkim: "New DKIM key created; publish the new record",
      password: "Password changed",
      mailboxCreated: (address: string) => `Mailbox ${address} created`,
      mailboxRemoved: (address: string) => `Mailbox ${address} deleted`,
      aliasCreated: (address: string) => `Alias ${address} created`,
      aliasRemoved: (address: string) => `Alias ${address} deleted`,
    },
    server: {
      title: "Mail server",
      description:
        "Status of the services that deliver mail for every domain. Domains and mailboxes are managed in each subscription's Mail tab.",
      services: "Mail services",
      missingLead: "The mail services are not installed.",
      missing: "Install Postfix and Dovecot to send and receive mail.",
      devLead: "Mail is not active on this server.",
      dev: "Changes are saved and rendered, but no mail is delivered.",
      openServices: "Open services",
      system: {
        title: "Server mail",
        description:
          "Mail for the server's own name is delivered here: root, postmaster, abuse and the other role addresses (cron output, bounces) go to the admin address.",
        hostname: "Mail host name",
        noHostname: "Not set",
        adminEmail: "System mail goes to",
        adminEmailHint:
          "Mail for root, postmaster, abuse, hostmaster, webmaster, security and mailer-daemon of the host name. Leave empty for the first admin's address.",
        firstAdmin: (email: string) => `${email} (first admin)`,
        noAdmin: "No address: system mail stays undelivered",
        aliases: "Delivered to it",
        records: "Host name records",
        recordsHint:
          "PHP mail() of sites whose domain has no mail here, cron output and bounces leave as <user>@<host name>, signed with this key. Publish both so Gmail and others accept them.",
        recheck: "Check again",
      },
      webmail: {
        title: "Webmail (Roundcube)",
        description:
          "Browser mail client served at webmail.<domain> for every mail domain.",
        status: "Status",
        running: "Running",
        stopped: "Installed, not running",
        notInstalled: "Not installed",
        disabled: "Disabled",
        version: "Version",
        domains: "Domains with webmail",
        unavailable:
          "Webmail is not set up on this server. Run the installer again with --mail to add it.",
        disabledHint:
          "Webmail is switched off (METRIAL_WEBMAIL is not set). Changes are saved but no webmail is served.",
        notRunning:
          "Roundcube is installed but its PHP-FPM or nginx part is not running. Check Services.",
      },
    },
    page: {
      description: "Every mailbox on the server.",
      empty: {
        title: "No mailboxes yet",
        description:
          "Mailboxes are created in the Mail tab of a subscription and listed here.",
      },
    },
  },
  tr: {
    tab: "E-posta",
    pageTitle: "E-posta",
    pageDescription: "Tüm aboneliklerdeki e-posta kutuları.",
    serverOffTitle: "Bu sunucuda e-posta servisi etkin değil.",
    serverOff:
      "METRIAL_MAIL=1 ayarla (bkz. docs/mail.md). Değişiklikler kaydedilir ve yazılır ama posta teslim edilmez.",
    serverOffAdmin:
      "Değişiklikler kaydedilir ama posta sunucusu kurulana kadar posta teslim edilmez.",
    serverOffCustomer: "Bu sunucuda e-posta henüz kullanılamıyor.",
    openMailServer: "Posta sunucusu",
    suspendedTitle: "Bu abonelik askıda.",
    suspended:
      "Gelen posta geçici hatayla ertelenir ve posta kutusu girişleri reddedilir.",
    domains: {
      title: "E-posta alan adları",
      columns: {
        domain: "Alan adı",
        status: "E-posta",
        mailboxes: "Posta kutuları",
        catchAll: "Tümünü yakala",
        actions: "İşlemler",
      },
      status: {
        on: "Açık",
        off: "Kapalı",
        none: "Kurulmadı",
        unsupported: "Kullanılamaz",
      },
      enable: "E-postayı aç",
      disable: "E-postayı kapat",
      dns: "DNS kayıtları",
      catchAll: "Tümünü yakala",
      dkim: "Yeni DKIM anahtarı",
      remove: "E-postayı kaldır",
      menu: (name: string) => `${name} e-posta işlemleri`,
      noCatchAll: "-",
      summary: (mailboxes: number, catchAll: string[]) =>
        `${mailboxes} posta kutusu${
          catchAll.length > 0 ? ` · Tümünü yakala: ${catchAll.join(", ")}` : ""
        }`,
      summaryOff: "Bu alan adında e-posta kapalı.",
      summaryNone: "Bu alan adında e-posta kurulmadı.",
      summaryUnsupported: "Bu alan adında e-posta kullanılamaz.",
      switchLabel: (name: string) => `${name} e-postası`,
      adminOnly: "E-postayı yalnızca yönetici kapatabilir.",
      dnsBadge: {
        ok: "DNS yayında",
        partial: "DNS eksik",
        mismatch: "DNS farklı",
        missing: "DNS gerekli",
        checking: "DNS kontrol ediliyor",
        failed: "DNS bilinmiyor",
      },
      dnsHint: {
        ok: "Gerekli tüm e-posta kayıtları yayında. Görmek için tıkla.",
        partial:
          "Gerekli e-posta kayıtlarının bir kısmı eksik. Hangilerinin yayınlanacağını görmek için tıkla.",
        mismatch:
          "Bazı kayıtlar başka bir yeri gösteriyor. Karşılaştırıp düzeltmek için tıkla.",
        missing:
          "E-posta kayıtlarını alan adının DNS sağlayıcısında yayınla. Görmek için tıkla.",
        checking: "Alan adının e-posta kayıtlarına bakılıyor...",
        failed: "DNS sorgusu başarısız oldu. Yeniden denemek için tıkla.",
      },
      offShort: "E-posta kapalı",
      noneShort: "E-posta kurulmadı",
      unsupportedShort: "E-posta kullanılamaz",
      webmail: {
        column: "Web postası",
        open: "Web postasını aç",
        label: (name: string) => `${name} web postasını aç`,
        noCertificate: (host: string) =>
          `${host} için henüz sertifika yok: alan adının sertifikasını al veya yenile.`,
        noHttps: "Web postası HTTPS'siz",
        opening: (address: string) => `${address} web postası açılıyor...`,
        loginAs: "Şu kutuyla gir",
        loginPage: (name: string) => `${name} giriş sayfası`,
        fallback: (reason: string) =>
          `Bunun yerine web postası giriş sayfası açıldı: ${reason}`,
      },
    },
    mailboxes: {
      title: "Posta kutuları",
      description: (used: number, max: number) =>
        `${max} posta kutusundan ${used} kullanılıyor`,
      usage: (used: string, disk: string) =>
        `posta ${disk} içinde ${used} kullanıyor`,
      unlimitedDisk: "sınırsız disk",
      diskFull:
        "Aboneliğin diski dolu: yeni posta kutusu eklenemez ve sınırsız posta kutuları daha fazla posta saklayamaz.",
      add: "Posta kutusu oluştur",
      footnote: (used: number, max: number, usage: string) =>
        max > 0
          ? `${max} posta kutusundan ${used} · ${usage}`
          : `${used} posta kutusu (sınırsız) · ${usage}`,
      clientSettings: "E-posta istemcisi ayarları",
      emptyHero: {
        title: "Henüz posta kutusu yok",
        description:
          "Kendi alan adında posta alıp göndermek için bir posta kutusu oluştur.",
      },
      limitReached: "Paketin posta kutusu sınırına ulaşıldı.",
      noDomain: "Önce bir alan adında e-postayı aç.",
      empty: "Henüz posta kutusu yok.",
      search: "Posta kutusu ara",
      filter: {
        domain: "Alan adı",
        autoreply: "Otomatik yanıt",
        quota: "Kota",
        usage: "Kullanım",
        quotaUnlimited: "Sınırsız",
        quotaLimited: "Sınırlı",
        usageOk: "%75'ten az",
        usageHigh: "%75 ve üzeri",
        usageFull: "%90 ve üzeri",
      },
      columns: {
        address: "Adres",
        subscription: "Abonelik",
        usage: "Kullanım",
        autoreply: "Otomatik yanıt",
        created: "Oluşturulma",
        actions: "İşlemler",
      },
      unlimited: "Sınırsız",
      noMail: "Henüz posta yok",
      of: (used: string, quota: string) => `${used} / ${quota}`,
      usedUnlimited: (used: string) => `${used} · sınırsız`,
      autoreplyOn: "Açık",
      autoreplyOff: "Kapalı",
      menu: (address: string) => `${address} işlemleri`,
      quota: "Kotayı değiştir",
      autoreply: "Otomatik yanıt",
      forward: "Yönlendirme",
      password: "Parolayı değiştir",
      webmail: "Web postasını aç",
      remove: "Sil",
    },
    aliases: {
      title: "Takma adlar ve yönlendirmeler",
      description:
        "Bir veya daha fazla posta kutusuna ya da dış adrese teslim eden adresler.",
      add: "Takma ad oluştur",
      empty: "Henüz takma ad yok.",
      search: "Takma ad ara",
      filterDomain: "Alan adı",
      emptyHero: {
        title: "Henüz takma ad yok",
        description:
          "Bir adresi bir veya daha fazla posta kutusuna ya da dış adrese yönlendirmek için takma ad oluştur.",
      },
      columns: {
        address: "Takma ad",
        targets: "Teslim edilen",
        created: "Oluşturulma",
        actions: "İşlemler",
      },
      menu: (address: string) => `${address} işlemleri`,
      edit: "Hedefleri düzenle",
      remove: "Sil",
    },
    client: {
      title: "E-posta istemcisi ayarları",
      description:
        "Kullanıcı adı olarak tam adresi ve posta kutusu parolasını kullan.",
      server: "Sunucu",
      imap: "IMAP (gelen)",
      pop3: "POP3 (gelen)",
      smtp: "SMTP (giden)",
      username: "Kullanıcı adı",
      usernameValue: "Tam e-posta adresi",
      ssl: "SSL/TLS",
      starttls: "STARTTLS",
      port: (port: number, security: string) => `Port ${port}, ${security}`,
      webmail:
        "Bu sunucuda web postası yok. Yönetici kurulum betiğini --mail ile yeniden çalıştırarak ekleyebilir.",
      webmailAvailable:
        "Web postası (Roundcube) webmail.<alan adın> adresinde çalışır; Web postasını aç düğmesiyle aç.",
    },
    dns: {
      title: "DNS kayıtları",
      description: "Bu kayıtları alan adının DNS sağlayıcısında yayınla.",
      recheck: "Yeniden kontrol et",
      checking: "Kontrol ediliyor...",
      columns: {
        type: "Tür",
        name: "Ad",
        value: "Değer",
        status: "Durum",
      },
      purposes: {
        mx: "Posta sunucusu",
        host: "Posta sunucusu adresi",
        spf: "SPF",
        dkim: "DKIM",
        dmarc: "DMARC",
        client: "İstemci otomatik yapılandırma (isteğe bağlı)",
        webmail: "Web postası adresi (isteğe bağlı)",
      },
      status: {
        ok: "Tamam",
        partial: "Kısmen",
        mismatch: "Farklı",
        missing: "Eksik",
        error: "Sorgu başarısız",
        pending: "Mail sunucu adı gerekli",
      },
      setHostname:
        "Önce mail sunucu adını ayarla (Araçlar ve ayarlar › Mail sunucusu).",
      optional: "İsteğe bağlı",
      found: (values: string) => `Şu an: ${values}`,
      reason: "Neden",
      differs: "Neyin farklı olduğu",
      moreDiffers: (n: number) => `ve ${n} tane daha`,
      copy: "Değeri kopyala",
      copied: "Kopyalandı",
    },
    createMailbox: {
      title: "Posta kutusu ekle",
      description:
        "Parolayı boş bırakırsan bir parola üretilir; yalnızca bir kez gösterilir.",
      domain: "Alan adı",
      address: "Adres",
      quota: "Kota (MB)",
      quotaHint: (disk: string) =>
        `0 = sınırsız: kendi sınırı yok, aboneliğin diskini (${disk}) paylaşır. Kota en fazla ${disk} olabilir.`,
      quotaUnlimited: "0 = sınırsız.",
      password: "Parola",
      passwordHint: "8 ile 128 karakter. Boş: parola üret.",
      submit: "Posta kutusu oluştur",
    },
    firstRun: {
      title: "E-posta kapalı",
      description:
        "Posta kutusu, takma ad ve yönlendirme oluşturmak için bir alan adında e-postayı aç.",
      enable: (name: string) => `${name} için e-postayı aç`,
      none: "Bu aboneliğin hiçbir alan adında e-posta kullanılamaz.",
    },
    editMailbox: {
      title: "Kotayı değiştir",
      autoreplyTitle: "Otomatik yanıt",
      quota: "Kota (MB)",
      quotaHint:
        "0 = sınırsız: kendi sınırı yok; paketin disk sınırı varsa aboneliğin diskini paylaşır.",
      autoreply: "Otomatik yanıt",
      autoreplyHint:
        "Açıkken her gönderene günde en fazla bir kez yanıt verir.",
      subject: "Konu",
      body: "Metin",
      until: "Son gün (isteğe bağlı)",
      forwardTitle: "Yönlendirme",
      forwardTo: "Kopyasını şuraya yönlendir",
      forwardToHint:
        "Yerel ya da harici adresler; her satıra bir adres ya da virgülle ayır. Yönlendirmeyi kapatmak için boş bırak.",
      forwardKeepCopy: "Bu posta kutusunda bir kopya sakla",
      forwardKeepCopyHint:
        "Kapalı: posta yalnızca yukarıdaki adreslere gider. Posta kutusunun kendisine hiçbir şey ulaşmaz, bu yüzden otomatik yanıtı da çalışmaz.",
      submit: "Kaydet",
    },
    password: {
      title: "Parolayı değiştir",
      description: (address: string) =>
        `${address} için yeni bir parola ayarlar. Eski parolayı kullanan istemciler güncellenmeli.`,
      password: "Yeni parola",
      hint: "Boş: parola üret.",
      submit: "Parolayı değiştir",
    },
    credentials: {
      title: "Posta kutusu parolası",
      description:
        "Parolayı şimdi kopyala. Saklanmaz ve bir daha gösterilemez.",
      address: "Adres",
      password: "Parola",
      copy: "Kopyala",
      copied: "Kopyalandı",
      done: "Tamam",
    },
    alias: {
      createTitle: "Takma ad ekle",
      editTitle: "Takma adı düzenle",
      description: "Takma ada gelen posta her hedef adrese teslim edilir.",
      domain: "Alan adı",
      address: "Takma ad adresi",
      targets: "Teslim edilecek adresler",
      targetsHint: "Her satıra bir adres ya da virgülle ayır.",
      submit: "Takma adı kaydet",
    },
    catchAll: {
      title: "Tümünü yakala",
      description: (name: string) =>
        `${name} için bilinmeyen adreslere gelen postanın gideceği yer. Reddetmek için boş bırak.`,
      targets: "Teslim edilecek adresler",
      submit: "Kaydet",
    },
    dkim: {
      title: "Yeni DKIM anahtarı",
      description: (name: string) =>
        `${name} için yeni bir seçici altında yeni anahtar oluşturur. Yeni DKIM kaydını hemen yayınla; posta bundan sonra yeni anahtarla imzalanır.`,
      submit: "Anahtar oluştur",
    },
    disable: {
      title: "E-postayı kapat",
      description: (name: string) =>
        `Sunucu ${name} için posta kabul etmeyi ve posta kutusu girişlerini durdurur. Posta kutuları, takma adlar ve saklanan posta korunur.`,
      submit: "Kapat",
    },
    removeMail: {
      title: "E-postayı kaldır",
      description: (name: string) =>
        `${name} alan adından e-posta kalıcı olarak kaldırılır.`,
      consequences: [
        "Alan adının tüm posta kutuları ve saklanan tüm posta",
        "Tüm takma adlar ve tümünü yakala adresi",
        "DKIM anahtarı",
      ],
      confirm: (name: string) => `Onaylamak için ${name} yaz`,
      submit: "E-postayı kaldır",
    },
    removeMailbox: {
      title: "Posta kutusunu sil",
      description: (address: string) => `${address} kalıcı olarak silinir.`,
      consequences: [
        "Posta kutusunda saklanan tüm posta",
        "Parolası ve otomatik yanıtı",
      ],
      confirm: (address: string) => `Onaylamak için ${address} yaz`,
      submit: "Posta kutusunu sil",
    },
    removeAlias: {
      title: "Takma adı sil",
      description: (address: string) =>
        `Bundan sonra ${address} adresine gelen posta reddedilir (tümünü yakala yoksa).`,
      submit: "Takma adı sil",
    },
    toasts: {
      enabled: (name: string) => `${name} için e-posta açık`,
      disabled: (name: string) => `${name} için e-posta kapalı`,
      removed: (name: string) => `${name} alan adından e-posta kaldırıldı`,
      saved: "Kaydedildi",
      dkim: "Yeni DKIM anahtarı oluşturuldu; yeni kaydı yayınla",
      password: "Parola değiştirildi",
      mailboxCreated: (address: string) =>
        `${address} posta kutusu oluşturuldu`,
      mailboxRemoved: (address: string) => `${address} posta kutusu silindi`,
      aliasCreated: (address: string) => `${address} takma adı oluşturuldu`,
      aliasRemoved: (address: string) => `${address} takma adı silindi`,
    },
    server: {
      title: "Mail sunucusu",
      description:
        "Her alan adı için posta ileten servislerin durumu. Alan adları ve posta kutuları her aboneliğin E-posta sekmesinde yönetilir.",
      services: "Posta servisleri",
      missingLead: "Posta servisleri kurulu değil.",
      missing: "Posta almak ve göndermek için Postfix ve Dovecot kur.",
      devLead: "Bu sunucuda e-posta servisi etkin değil.",
      dev: "Değişiklikler kaydedilir ve yazılır ama posta teslim edilmez.",
      openServices: "Servisleri aç",
      system: {
        title: "Sunucu postası",
        description:
          "Sunucunun kendi adına gelen posta burada teslim edilir: root, postmaster, abuse ve diğer rol adresleri (cron çıktısı, geri dönen postalar) yönetici adresine gider.",
        hostname: "Mail sunucu adı",
        noHostname: "Ayarlı değil",
        adminEmail: "Sistem postasının gittiği adres",
        adminEmailHint:
          "Sunucu adındaki root, postmaster, abuse, hostmaster, webmaster, security ve mailer-daemon adreslerine gelen posta. Boş bırakılırsa ilk yöneticinin adresi kullanılır.",
        firstAdmin: (email: string) => `${email} (ilk yönetici)`,
        noAdmin: "Adres yok: sistem postası teslim edilemez",
        aliases: "Ona giden adresler",
        records: "Sunucu adının kayıtları",
        recordsHint:
          "Alan adının postası burada olmayan sitelerin PHP mail() iletileri, cron çıktısı ve geri dönen postalar <kullanıcı>@<sunucu adı> olarak bu anahtarla imzalanıp gider. Gmail ve diğerlerinin kabul etmesi için ikisini de yayınla.",
        recheck: "Yeniden kontrol et",
      },
      webmail: {
        title: "Web postası (Roundcube)",
        description:
          "Her e-posta alan adı için webmail.<alan adı> adresinde sunulan tarayıcı posta istemcisi.",
        status: "Durum",
        running: "Çalışıyor",
        stopped: "Kurulu, çalışmıyor",
        notInstalled: "Kurulu değil",
        disabled: "Kapalı",
        version: "Sürüm",
        domains: "Web postası olan alan adları",
        unavailable:
          "Bu sunucuda web postası kurulu değil. Eklemek için kurulum betiğini --mail ile yeniden çalıştır.",
        disabledHint:
          "Web postası kapalı (METRIAL_WEBMAIL ayarlı değil). Değişiklikler kaydedilir ama web postası sunulmaz.",
        notRunning:
          "Roundcube kurulu ama PHP-FPM veya nginx kısmı çalışmıyor. Servisleri kontrol et.",
      },
    },
    page: {
      description: "Sunucudaki tüm posta kutuları.",
      empty: {
        title: "Henüz posta kutusu yok",
        description:
          "Posta kutuları aboneliğin E-posta sekmesinde oluşturulur ve burada listelenir.",
      },
    },
  },
})
