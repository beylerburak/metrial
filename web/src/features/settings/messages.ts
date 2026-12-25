import { defineMessages } from "@/i18n"

type Field = { label: string; description: string }
type Entry = { title: string; description: string }

export const settingsMessages = defineMessages({
  en: {
    hub: {
      title: "Tools & Settings",
      description: "Everything that applies to the whole server.",
      groups: {
        panel: "Panel",
        hosting: "Hosting",
        migration: "Migration",
        security: "Security",
        system: "System",
      },
      entries: {
        serverSetup: {
          title: "Server setup",
          description: "Addresses, certificate, mail name and first plan",
        },
        general: {
          title: "General",
          description: "Public URL, public IP and Let's Encrypt contact",
        },
        email: {
          title: "Outgoing email",
          description: "SMTP account for invites and notifications",
        },
        notifications: {
          title: "Notifications",
          description: "Where the panel sends alerts",
        },
        team: {
          title: "Team",
          description: "Admins and staff who manage this panel",
        },
        tokens: {
          title: "API tokens",
          description: "Access for scripts, the CLI and AI assistants",
        },
        databaseServers: {
          title: "Database servers",
          description: "MariaDB and PostgreSQL for customer databases",
        },
        mailServer: {
          title: "Mail server",
          description: "Mail host name and status of the mail stack",
        },
        dnsProviders: {
          title: "DNS providers",
          description: "Accounts for wildcard certificates",
        },
        cloudflare: {
          title: "Cloudflare",
          description: "Real visitor IPs for sites behind Cloudflare",
        },
        builds: {
          title: "Builds",
          description: "Build concurrency, memory and the live queue",
        },
        backups: {
          title: "Backup storage",
          description: "Where backups go and the default schedule",
        },
        importPlesk: {
          title: "Import from Plesk",
          description: "Move subscriptions from a Plesk server",
        },
        security: {
          title: "Security check",
          description: "Score, fixes and two-factor sign-in",
        },
        firewall: {
          title: "Firewall",
          description: "Ports and allowed addresses",
        },
        ipBans: {
          title: "Brute-force protection",
          description: "Blocking repeated failed sign-ins",
        },
        services: {
          title: "Services",
          description: "Status, restart and reload of server services",
        },
        updates: {
          title: "Updates",
          description: "New versions of metrial and what changed in them",
        },
        diagnostics: {
          title: "Diagnostics",
          description: "Checks that this server is set up correctly",
        },
        logs: {
          title: "Logs",
          description: "Search the web server logs of every site.",
        },
        activity: {
          title: "Action log",
          description: "Everything changed through the panel, CLI and MCP",
        },
      } as Record<string, Entry>,
    },
    general: {
      title: "General",
      description: "How the panel is reached and who Let's Encrypt writes to.",
    },
    email: {
      title: "Outgoing email",
      description:
        "The SMTP account the panel uses for invites and notifications.",
    },
    fields: {
      google_client_id: {
        label: "Google OAuth client ID",
        description:
          "Client ID of the Google Cloud project used for Google Drive backups.",
      },
      google_client_secret: {
        label: "Google OAuth client secret",
        description: "Stored encrypted. Never shown again.",
      },
      google_picker_api_key: {
        label: "Google Picker API key",
        description:
          "Browser API key of the same Cloud project, restricted to the Picker API and this panel's address.",
      },
      google_app_id: {
        label: "Google Cloud project number",
        description:
          "Digits only (the app ID). Folders picked in the Google Picker are shared with this app.",
      },
      public_url: {
        label: "Public URL",
        description: "Base of invite links, webhook URLs and the MCP endpoint.",
      },
      build_concurrency: {
        label: "Builds at once",
        description:
          "Builds that may run at the same time on this server. Empty = automatic.",
      },
      build_concurrency_subscription: {
        label: "Builds at once per subscription",
        description: "Builds one subscription may run at the same time.",
      },
      build_memory_reserve_mb: {
        label: "Memory kept free (MB)",
        description:
          "Memory builds never take, so the server and sites stay responsive. Empty = automatic.",
      },
      build_memory_default_mb: {
        label: "Default build memory (MB)",
        description:
          "Memory cap of a build when the site has no setting of its own. Empty = automatic.",
      },
      acme_email: {
        label: "Let's Encrypt contact",
        description:
          "Let's Encrypt warns this address about expiring certificates.",
      },
      public_ipv4: {
        label: "Public IPv4",
        description:
          "The address DNS records point to (A records, SPF). Behind NAT, the router's public address.",
      },
      public_ipv6: {
        label: "Public IPv6",
        description:
          "AAAA records. Leave empty when the server has no public IPv6.",
      },
      mail_hostname: {
        label: "Mail host name",
        description:
          "A fully qualified name (e.g. mail.example.com) that resolves to this server: MX records and mail clients use it when a domain has no certificate for mail.<domain>.",
      },
      mail_admin_email: {
        label: "System mail address",
        description:
          "Where mail for root, postmaster, abuse, ... of the server's host name goes. Empty: the first admin's address.",
      },
      mail_legacy_auth: {
        label: "CRAM-MD5 and DIGEST-MD5 logins",
        description:
          "For old mail clients set to 'encrypted password'. Only mailboxes whose password was set since this version can use them.",
      },
      smtp_host: { label: "SMTP host", description: "e.g. smtp.example.com" },
      smtp_port: {
        label: "SMTP port",
        description: "587 for STARTTLS, 465 for TLS.",
      },
      smtp_tls: {
        label: "Encryption",
        description: "None is for local relays only.",
      },
      smtp_user: {
        label: "SMTP username",
        description: "Leave empty when the server needs no login.",
      },
      smtp_password: {
        label: "SMTP password",
        description: "Stored encrypted. The current one is never shown.",
      },
      smtp_from: {
        label: "Sender address",
        description: "From address of every email the panel sends.",
      },
    } as Record<string, Field>,
    options: {
      starttls: "STARTTLS",
      tls: "TLS",
      none: "None",
    } as Record<string, string>,
    network: {
      publicIps: "Public IP addresses",
      publicDescription:
        "DNS records (A/AAAA, SPF) and the import checklist use these. Nothing is probed over the internet: the panel only sees its own interfaces.",
      detected: (iface: string) => `detected on ${iface}`,
      fromSetting: "set in the panel",
      fromEnv: "from the server environment",
      none: "Not known",
      addresses: "Addresses of this server",
      scopes: {
        public: "public",
        private: "private network",
        tailscale: "Tailscale",
        loopback: "loopback",
        link_local: "link-local",
      } as Record<string, string>,
      onlyPrivateLead: "Only private addresses are known.",
      onlyPrivate:
        "This server sits behind NAT or has no public address on its interfaces. Set the public IP so DNS suggestions point to the right place.",
      mailTitle: "Mail host name",
      mailDescription:
        "The server's own mail name: MX target, mail client host and the default mail certificate.",
      mailUnsetLead: "The mail host name is not set.",
      mailRejected: (name: string) =>
        `${name} is not a fully qualified name, so MX records and client settings cannot be given. Set a name like mail.example.com that resolves to this server.`,
      mailUnset:
        "MX records and mail client settings need a fully qualified name that resolves to this server.",
      mailNoResolveLead: "The mail host name does not resolve.",
      mailNoResolve: (name: string) =>
        `Add an A record for ${name} pointing to this server; mail from other servers is refused until it resolves.`,
      mailElsewhereLead: "The mail host name points elsewhere.",
      mailElsewhere: (name: string, ips: string) =>
        `${name} resolves to ${ips}, not to this server.`,
      resolvesTo: (ips: string) => `resolves to ${ips}`,
    },
    fromEnv: "From the server environment. Type to override.",
    rows: {
      notSet: "Not set",
      fromEnvValue: (value: string) => `${value} · from the server environment`,
      defaultValue: (value: string) => `${value} · default`,
      server: "SMTP server",
      serverValue: (host: string, port: string, tls: string) =>
        `${host}:${port} · ${tls}`,
      login: "Sign-in",
      noLogin: "No sign-in",
      loginValue: (user: string, password: string) =>
        `${user} · password ${password.toLowerCase()}`,
      test: "Test email",
      testText: "Sends a short message with the saved settings.",
    },
    secretSet: "Set",
    secretNotSet: "Not set",
    secretRemoving: "Will be removed when you save",
    change: "Change",
    set: "Set",
    remove: "Remove",
    cancel: "Cancel",
    save: "Save",
    resetForm: "Reset",
    saved: "Settings saved",
    smtpMissing: {
      lead: "Outgoing email is not set up yet.",
      text: "Set the SMTP host and sender address to send invites and notifications.",
    },
    smtpTest: {
      button: "Send test email",
      title: "Send a test email",
      description: "Sends a short message with the saved SMTP settings.",
      to: "Recipient",
      submit: "Send",
      sent: (to: string) => `Test email sent to ${to}`,
    },
  },
  tr: {
    hub: {
      title: "Araçlar ve ayarlar",
      description: "Sunucunun tamamını ilgilendiren her şey.",
      groups: {
        panel: "Panel",
        hosting: "Hosting",
        migration: "Taşıma",
        security: "Güvenlik",
        system: "Sistem",
      },
      entries: {
        serverSetup: {
          title: "Sunucu kurulumu",
          description: "Adresler, sertifika, posta adı ve ilk paket",
        },
        general: {
          title: "Genel",
          description: "Genel URL, genel IP ve Let's Encrypt iletişim adresi",
        },
        email: {
          title: "Giden e-posta",
          description: "Davet ve bildirimler için SMTP hesabı",
        },
        notifications: {
          title: "Bildirimler",
          description: "Panelin uyarıları nereye gönderdiği",
        },
        team: {
          title: "Ekip",
          description: "Bu paneli yöneten yöneticiler ve çalışanlar",
        },
        tokens: {
          title: "API anahtarları",
          description: "Betikler, CLI ve yapay zekâ asistanları için erişim",
        },
        databaseServers: {
          title: "Veritabanı sunucuları",
          description: "Müşteri veritabanları için MariaDB ve PostgreSQL",
        },
        mailServer: {
          title: "Mail sunucusu",
          description: "Mail sunucu adı ve posta altyapısının durumu",
        },
        dnsProviders: {
          title: "DNS sağlayıcıları",
          description: "Joker karakterli sertifikalar için hesaplar",
        },
        cloudflare: {
          title: "Cloudflare",
          description:
            "Cloudflare arkasındaki siteler için gerçek ziyaretçi IP'si",
        },
        builds: {
          title: "Derlemeler",
          description: "Derleme eşzamanlılığı, bellek ve canlı kuyruk",
        },
        backups: {
          title: "Yedek depolama",
          description: "Yedeklerin gittiği yer ve varsayılan zamanlama",
        },
        importPlesk: {
          title: "Plesk'ten içe aktar",
          description: "Bir Plesk sunucusundaki abonelikleri taşı",
        },
        security: {
          title: "Güvenlik denetimi",
          description: "Puan, düzeltmeler ve iki adımlı giriş",
        },
        firewall: {
          title: "Güvenlik duvarı",
          description: "Portlar ve izin verilen adresler",
        },
        ipBans: {
          title: "Kaba kuvvet koruması",
          description: "Tekrarlanan başarısız girişleri engelleme",
        },
        services: {
          title: "Servisler",
          description:
            "Sunucu servislerinin durumu, yeniden başlatma ve yenileme",
        },
        updates: {
          title: "Güncellemeler",
          description: "metrial'in yeni sürümleri ve değişiklikler",
        },
        diagnostics: {
          title: "Tanılama",
          description: "Bu sunucunun doğru kurulduğunu denetler",
        },
        logs: {
          title: "Loglar",
          description: "Tüm sitelerin web sunucusu loglarında ara.",
        },
        activity: {
          title: "İşlem günlüğü",
          description: "Panel, CLI ve MCP ile yapılan tüm değişiklikler",
        },
      } as Record<string, Entry>,
    },
    general: {
      title: "Genel",
      description: "Panele nasıl ulaşılır ve Let's Encrypt kime yazar.",
    },
    email: {
      title: "Giden e-posta",
      description: "Panelin davet ve bildirimler için kullandığı SMTP hesabı.",
    },
    fields: {
      google_client_id: {
        label: "Google OAuth istemci kimliği",
        description:
          "Google Drive yedekleri için kullanılan Google Cloud projesinin istemci kimliği.",
      },
      google_client_secret: {
        label: "Google OAuth istemci gizli anahtarı",
        description: "Şifreli saklanır. Bir daha gösterilmez.",
      },
      google_picker_api_key: {
        label: "Google Picker API anahtarı",
        description:
          "Aynı Cloud projesinin tarayıcı API anahtarı; Picker API'si ve bu panelin adresiyle sınırlandırılmış olmalı.",
      },
      google_app_id: {
        label: "Google Cloud proje numarası",
        description:
          "Yalnızca rakamlar (uygulama kimliği). Google Picker'da seçilen klasörler bu uygulamayla paylaşılır.",
      },
      public_url: {
        label: "Genel URL",
        description:
          "Davet bağlantıları, webhook adresleri ve MCP uç noktasının temeli.",
      },
      build_concurrency: {
        label: "Aynı anda derleme",
        description:
          "Bu sunucuda aynı anda çalışabilecek derleme sayısı. Boş = otomatik.",
      },
      build_concurrency_subscription: {
        label: "Abonelik başına aynı anda derleme",
        description:
          "Bir aboneliğin aynı anda çalıştırabileceği derleme sayısı.",
      },
      build_memory_reserve_mb: {
        label: "Boş tutulan bellek (MB)",
        description:
          "Sunucu ve siteler yanıt vermeye devam etsin diye derlemelerin dokunmadığı bellek. Boş = otomatik.",
      },
      build_memory_default_mb: {
        label: "Varsayılan derleme belleği (MB)",
        description:
          "Sitenin kendi ayarı yoksa bir derlemenin bellek sınırı. Boş = otomatik.",
      },
      acme_email: {
        label: "Let's Encrypt iletişim adresi",
        description:
          "Let's Encrypt süresi dolan sertifikalar için bu adresi uyarır.",
      },
      public_ipv4: {
        label: "Genel IPv4",
        description:
          "DNS kayıtlarının gösterdiği adres (A kayıtları, SPF). NAT arkasında modemin genel adresi.",
      },
      public_ipv6: {
        label: "Genel IPv6",
        description:
          "AAAA kayıtları. Sunucunun genel IPv6 adresi yoksa boş bırak.",
      },
      mail_hostname: {
        label: "Mail sunucu adı",
        description:
          "Bu sunucuya çözülen tam nitelikli bir ad (ör. mail.example.com): alan adının mail.<alan adı> sertifikası yoksa MX kayıtları ve posta istemcileri bunu kullanır.",
      },
      mail_admin_email: {
        label: "Sistem postası adresi",
        description:
          "Sunucu adındaki root, postmaster, abuse, ... adreslerine gelen postanın gittiği yer. Boş: ilk yöneticinin adresi.",
      },
      mail_legacy_auth: {
        label: "CRAM-MD5 ve DIGEST-MD5 girişleri",
        description:
          "'Şifreli parola' ayarlı eski posta istemcileri için. Yalnızca parolası bu sürümden beri belirlenmiş posta kutuları kullanabilir.",
      },
      smtp_host: {
        label: "SMTP sunucusu",
        description: "ör. smtp.example.com",
      },
      smtp_port: {
        label: "SMTP portu",
        description: "STARTTLS için 587, TLS için 465.",
      },
      smtp_tls: {
        label: "Şifreleme",
        description: "Yok yalnızca yerel aktarıcılar içindir.",
      },
      smtp_user: {
        label: "SMTP kullanıcı adı",
        description: "Sunucu giriş istemiyorsa boş bırak.",
      },
      smtp_password: {
        label: "SMTP şifresi",
        description: "Şifreli saklanır. Mevcut değer hiç gösterilmez.",
      },
      smtp_from: {
        label: "Gönderen adresi",
        description: "Panelin gönderdiği her e-postanın gönderen adresi.",
      },
    } as Record<string, Field>,
    options: {
      starttls: "STARTTLS",
      tls: "TLS",
      none: "Yok",
    } as Record<string, string>,
    network: {
      publicIps: "Genel IP adresleri",
      publicDescription:
        "DNS kayıtları (A/AAAA, SPF) ve içe aktarma kontrol listesi bunları kullanır. İnternete sorgu yapılmaz: panel yalnızca kendi arayüzlerini görür.",
      detected: (iface: string) => `${iface} üzerinde bulundu`,
      fromSetting: "panelde ayarlandı",
      fromEnv: "sunucu ortamından",
      none: "Bilinmiyor",
      addresses: "Bu sunucunun adresleri",
      scopes: {
        public: "genel",
        private: "yerel ağ",
        tailscale: "Tailscale",
        loopback: "loopback",
        link_local: "link-local",
      } as Record<string, string>,
      onlyPrivateLead: "Yalnızca yerel adresler biliniyor.",
      onlyPrivate:
        "Bu sunucu NAT arkasında ya da arayüzlerinde genel adres yok. DNS önerilerinin doğru yeri göstermesi için genel IP'yi ayarla.",
      mailTitle: "Mail sunucu adı",
      mailDescription:
        "Sunucunun kendi posta adı: MX hedefi, posta istemcisi sunucusu ve varsayılan posta sertifikası.",
      mailUnsetLead: "Mail sunucu adı ayarlanmadı.",
      mailRejected: (name: string) =>
        `${name} tam nitelikli bir ad değil; MX kayıtları ve istemci ayarları verilemiyor. Bu sunucuya çözülen mail.example.com gibi bir ad ayarla.`,
      mailUnset:
        "MX kayıtları ve posta istemcisi ayarları için bu sunucuya çözülen tam nitelikli bir ad gerekir.",
      mailNoResolveLead: "Mail sunucu adı çözülmüyor.",
      mailNoResolve: (name: string) =>
        `${name} için bu sunucuyu gösteren bir A kaydı ekle; çözülene kadar diğer sunuculardan gelen posta reddedilir.`,
      mailElsewhereLead: "Mail sunucu adı başka yeri gösteriyor.",
      mailElsewhere: (name: string, ips: string) =>
        `${name} bu sunucuya değil ${ips} adresine çözülüyor.`,
      resolvesTo: (ips: string) => `${ips} adresine çözülüyor`,
    },
    fromEnv: "Sunucu ortamından. Değiştirmek için bir değer yaz.",
    rows: {
      notSet: "Ayarlanmadı",
      fromEnvValue: (value: string) => `${value} · sunucu ortamından`,
      defaultValue: (value: string) => `${value} · varsayılan`,
      server: "SMTP sunucusu",
      serverValue: (host: string, port: string, tls: string) =>
        `${host}:${port} · ${tls}`,
      login: "Oturum açma",
      noLogin: "Oturum açma yok",
      loginValue: (user: string, password: string) =>
        `${user} · parola ${password.toLocaleLowerCase("tr")}`,
      test: "Test e-postası",
      testText: "Kayıtlı ayarlarla kısa bir mesaj gönderir.",
    },
    secretSet: "Ayarlı",
    secretNotSet: "Ayarlı değil",
    secretRemoving: "Kaydedince kaldırılacak",
    change: "Değiştir",
    set: "Ayarla",
    remove: "Kaldır",
    cancel: "Vazgeç",
    save: "Kaydet",
    resetForm: "Sıfırla",
    saved: "Ayarlar kaydedildi",
    smtpMissing: {
      lead: "E-posta gönderimi henüz kurulmadı.",
      text: "Davet ve bildirim göndermek için SMTP sunucusunu ve gönderen adresini ayarla.",
    },
    smtpTest: {
      button: "Test e-postası gönder",
      title: "Test e-postası gönder",
      description: "Kayıtlı SMTP ayarlarıyla kısa bir ileti gönderir.",
      to: "Alıcı",
      submit: "Gönder",
      sent: (to: string) => `Test e-postası ${to} adresine gönderildi`,
    },
  },
})
