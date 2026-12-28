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
        hosting: "Sites and Mail",
        migration: "Migration",
        security: "Security",
        system: "System",
      },
      entries: {
        serverSetup: {
          title: "Server Setup",
          description: "Addresses, certificate, mail name and first plan",
        },
        general: {
          title: "General",
          description: "Public URL, public IP and Let's Encrypt contact",
        },
        email: {
          title: "Outgoing Email",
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
          title: "API Tokens",
          description: "Access for scripts, the CLI and AI assistants",
        },
        databaseServers: {
          title: "Database Servers",
          description: "MariaDB and PostgreSQL for customer databases",
        },
        mailServer: {
          title: "Mail Server",
          description: "Mail host name and status of the mail stack",
        },
        dnsProviders: {
          title: "DNS Providers",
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
          title: "Backup Storage",
          description: "Where backups go and the default schedule",
        },
        importPlesk: {
          title: "Import from Plesk",
          description: "Move subscriptions from a Plesk server",
        },
        security: {
          title: "Security Check",
          description: "Score, fixes and two-factor sign-in",
        },
        firewall: {
          title: "Firewall",
          description: "Ports and allowed addresses",
        },
        ipBans: {
          title: "Brute-Force Protection",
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
          title: "Action Log",
          description: "Everything changed through the panel, CLI and MCP",
        },
      } as Record<string, Entry>,
    },
    general: {
      title: "General",
      description: "How the panel is reached and who Let's Encrypt writes to.",
    },
    email: {
      title: "Outgoing Email",
      description:
        "The SMTP account the panel uses for invites and notifications.",
    },
    fields: {
      google_client_id: {
        label: "Google OAuth Client ID",
        description:
          "Client ID of the Google Cloud project used for Google Drive backups.",
      },
      google_client_secret: {
        label: "Google OAuth Client Secret",
        description: "Stored encrypted. Never shown again.",
      },
      google_picker_api_key: {
        label: "Google Picker API Key",
        description:
          "Browser API key of the same Cloud project, restricted to the Picker API and this panel's address.",
      },
      google_app_id: {
        label: "Google Cloud Project Number",
        description:
          "Digits only (the app ID). Folders picked in the Google Picker are shared with this app.",
      },
      public_url: {
        label: "Public URL",
        description: "Base of invite links, webhook URLs and the MCP endpoint.",
      },
      build_concurrency: {
        label: "Builds at Once",
        description:
          "Builds that may run at the same time on this server. Empty = automatic.",
      },
      build_concurrency_subscription: {
        label: "Builds at Once per Site",
        description: "Builds one site may run at the same time.",
      },
      build_memory_reserve_mb: {
        label: "Memory Kept Free (MB)",
        description:
          "Memory builds never take, so the server and sites stay responsive. Empty = automatic.",
      },
      build_memory_default_mb: {
        label: "Default Build Memory (MB)",
        description:
          "Memory cap of a build when the site has no setting of its own. Empty = automatic.",
      },
      acme_email: {
        label: "Let's Encrypt Contact",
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
        label: "Mail Host Name",
        description:
          "A fully qualified name (e.g. mail.example.com) that resolves to this server: MX records and mail clients use it when a domain has no certificate for mail.<domain>.",
      },
      mail_admin_email: {
        label: "System Mail Address",
        description:
          "Where mail for root, postmaster, abuse, ... of the server's host name goes. Empty: the first admin's address.",
      },
      mail_legacy_auth: {
        label: "CRAM-MD5 and DIGEST-MD5 Logins",
        description:
          "For old mail clients set to 'encrypted password'. Only mailboxes whose password was set since this version can use them.",
      },
      smtp_host: { label: "SMTP Host", description: "e.g. smtp.example.com" },
      smtp_port: {
        label: "SMTP Port",
        description: "587 for STARTTLS, 465 for TLS.",
      },
      smtp_tls: {
        label: "Encryption",
        description: "None is for local relays only.",
      },
      smtp_user: {
        label: "SMTP Username",
        description: "Leave empty when the server needs no login.",
      },
      smtp_password: {
        label: "SMTP Password",
        description: "Stored encrypted. The current one is never shown.",
      },
      smtp_from: {
        label: "Sender Address",
        description: "From address of every email the panel sends.",
      },
    } as Record<string, Field>,
    options: {
      starttls: "STARTTLS",
      tls: "TLS",
      none: "None",
    } as Record<string, string>,
    network: {
      publicIps: "Public IP Addresses",
      publicDescription:
        "DNS records (A/AAAA, SPF) and the import checklist use these. Nothing is probed over the internet: the panel only sees its own interfaces.",
      detected: (iface: string) => `detected on ${iface}`,
      fromSetting: "Set in the Panel",
      fromEnv: "From the Server Environment",
      none: "Not Known",
      addresses: "Addresses of This Server",
      scopes: {
        public: "Public",
        private: "Private Network",
        tailscale: "Tailscale",
        loopback: "Loopback",
        link_local: "Link-Local",
      } as Record<string, string>,
      onlyPrivateLead: "Only private addresses are known.",
      onlyPrivate:
        "This server sits behind NAT or has no public address on its interfaces. Set the public IP so DNS suggestions point to the right place.",
      mailTitle: "Mail Host Name",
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
      notSet: "Not Set",
      fromEnvValue: (value: string) => `${value} · from the server environment`,
      defaultValue: (value: string) => `${value} · default`,
      server: "SMTP Server",
      serverValue: (host: string, port: string, tls: string) =>
        `${host}:${port} · ${tls}`,
      login: "Sign-In",
      noLogin: "No Sign-In",
      loginValue: (user: string, password: string) =>
        `${user} · password ${password.toLowerCase()}`,
      test: "Test Email",
      testText: "Sends a short message with the saved settings.",
    },
    secretSet: "Set",
    secretNotSet: "Not Set",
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
      button: "Send Test Email",
      title: "Send a Test Email",
      description: "Sends a short message with the saved SMTP settings.",
      to: "Recipient",
      submit: "Send",
      sent: (to: string) => `Test email sent to ${to}`,
    },
  },
  tr: {
    hub: {
      title: "Araçlar ve Ayarlar",
      description: "Sunucunun tamamını ilgilendiren her şey.",
      groups: {
        panel: "Panel",
        hosting: "Siteler ve Posta",
        migration: "Taşıma",
        security: "Güvenlik",
        system: "Sistem",
      },
      entries: {
        serverSetup: {
          title: "Sunucu Kurulumu",
          description: "Adresler, sertifika, posta adı ve ilk paket",
        },
        general: {
          title: "Genel",
          description: "Genel URL, genel IP ve Let's Encrypt iletişim adresi",
        },
        email: {
          title: "Giden E-posta",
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
          title: "API Anahtarları",
          description: "Betikler, CLI ve yapay zekâ asistanları için erişim",
        },
        databaseServers: {
          title: "Veritabanı Sunucuları",
          description: "Müşteri veritabanları için MariaDB ve PostgreSQL",
        },
        mailServer: {
          title: "Mail Sunucusu",
          description: "Mail sunucu adı ve posta altyapısının durumu",
        },
        dnsProviders: {
          title: "DNS Sağlayıcıları",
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
          title: "Yedek Depolama",
          description: "Yedeklerin gittiği yer ve varsayılan zamanlama",
        },
        importPlesk: {
          title: "Plesk'ten İçe Aktar",
          description: "Bir Plesk sunucusundaki abonelikleri taşı",
        },
        security: {
          title: "Güvenlik Denetimi",
          description: "Puan, düzeltmeler ve iki adımlı giriş",
        },
        firewall: {
          title: "Güvenlik Duvarı",
          description: "Portlar ve izin verilen adresler",
        },
        ipBans: {
          title: "Kaba Kuvvet Koruması",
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
          title: "İşlem Günlüğü",
          description: "Panel, CLI ve MCP ile yapılan tüm değişiklikler",
        },
      } as Record<string, Entry>,
    },
    general: {
      title: "Genel",
      description: "Panele nasıl ulaşılır ve Let's Encrypt kime yazar.",
    },
    email: {
      title: "Giden E-posta",
      description: "Panelin davet ve bildirimler için kullandığı SMTP hesabı.",
    },
    fields: {
      google_client_id: {
        label: "Google OAuth İstemci Kimliği",
        description:
          "Google Drive yedekleri için kullanılan Google Cloud projesinin istemci kimliği.",
      },
      google_client_secret: {
        label: "Google OAuth İstemci Gizli Anahtarı",
        description: "Şifreli saklanır. Bir daha gösterilmez.",
      },
      google_picker_api_key: {
        label: "Google Picker API Anahtarı",
        description:
          "Aynı Cloud projesinin tarayıcı API anahtarı; Picker API'si ve bu panelin adresiyle sınırlandırılmış olmalı.",
      },
      google_app_id: {
        label: "Google Cloud Proje Numarası",
        description:
          "Yalnızca rakamlar (uygulama kimliği). Google Picker'da seçilen klasörler bu uygulamayla paylaşılır.",
      },
      public_url: {
        label: "Genel URL",
        description:
          "Davet bağlantıları, webhook adresleri ve MCP uç noktasının temeli.",
      },
      build_concurrency: {
        label: "Aynı Anda Derleme",
        description:
          "Bu sunucuda aynı anda çalışabilecek derleme sayısı. Boş = otomatik.",
      },
      build_concurrency_subscription: {
        label: "Site Başına Aynı Anda Derleme",
        description: "Bir sitenin aynı anda çalıştırabileceği derleme sayısı.",
      },
      build_memory_reserve_mb: {
        label: "Boş Tutulan Bellek (MB)",
        description:
          "Sunucu ve siteler yanıt vermeye devam etsin diye derlemelerin dokunmadığı bellek. Boş = otomatik.",
      },
      build_memory_default_mb: {
        label: "Varsayılan Derleme Belleği (MB)",
        description:
          "Sitenin kendi ayarı yoksa bir derlemenin bellek sınırı. Boş = otomatik.",
      },
      acme_email: {
        label: "Let's Encrypt İletişim Adresi",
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
        label: "Mail Sunucu Adı",
        description:
          "Bu sunucuya çözülen tam nitelikli bir ad (ör. mail.example.com): alan adının mail.<alan adı> sertifikası yoksa MX kayıtları ve posta istemcileri bunu kullanır.",
      },
      mail_admin_email: {
        label: "Sistem Postası Adresi",
        description:
          "Sunucu adındaki root, postmaster, abuse, ... adreslerine gelen postanın gittiği yer. Boş: ilk yöneticinin adresi.",
      },
      mail_legacy_auth: {
        label: "CRAM-MD5 ve DIGEST-MD5 Girişleri",
        description:
          "'Şifreli parola' ayarlı eski posta istemcileri için. Yalnızca parolası bu sürümden beri belirlenmiş posta kutuları kullanabilir.",
      },
      smtp_host: {
        label: "SMTP Sunucusu",
        description: "ör. smtp.example.com",
      },
      smtp_port: {
        label: "SMTP Portu",
        description: "STARTTLS için 587, TLS için 465.",
      },
      smtp_tls: {
        label: "Şifreleme",
        description: "Yok yalnızca yerel aktarıcılar içindir.",
      },
      smtp_user: {
        label: "SMTP Kullanıcı Adı",
        description: "Sunucu giriş istemiyorsa boş bırak.",
      },
      smtp_password: {
        label: "SMTP Şifresi",
        description: "Şifreli saklanır. Mevcut değer hiç gösterilmez.",
      },
      smtp_from: {
        label: "Gönderen Adresi",
        description: "Panelin gönderdiği her e-postanın gönderen adresi.",
      },
    } as Record<string, Field>,
    options: {
      starttls: "STARTTLS",
      tls: "TLS",
      none: "Yok",
    } as Record<string, string>,
    network: {
      publicIps: "Genel IP Adresleri",
      publicDescription:
        "DNS kayıtları (A/AAAA, SPF) ve içe aktarma kontrol listesi bunları kullanır. İnternete sorgu yapılmaz: panel yalnızca kendi arayüzlerini görür.",
      detected: (iface: string) => `${iface} üzerinde bulundu`,
      fromSetting: "Panelde Ayarlandı",
      fromEnv: "Sunucu Ortamından",
      none: "Bilinmiyor",
      addresses: "Bu Sunucunun Adresleri",
      scopes: {
        public: "Genel",
        private: "Yerel Ağ",
        tailscale: "Tailscale",
        loopback: "Loopback",
        link_local: "Link-local",
      } as Record<string, string>,
      onlyPrivateLead: "Yalnızca yerel adresler biliniyor.",
      onlyPrivate:
        "Bu sunucu NAT arkasında ya da arayüzlerinde genel adres yok. DNS önerilerinin doğru yeri göstermesi için genel IP'yi ayarla.",
      mailTitle: "Mail Sunucu Adı",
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
      server: "SMTP Sunucusu",
      serverValue: (host: string, port: string, tls: string) =>
        `${host}:${port} · ${tls}`,
      login: "Oturum Açma",
      noLogin: "Oturum Açma Yok",
      loginValue: (user: string, password: string) =>
        `${user} · parola ${password.toLocaleLowerCase("tr")}`,
      test: "Test E-postası",
      testText: "Kayıtlı ayarlarla kısa bir mesaj gönderir.",
    },
    secretSet: "Ayarlı",
    secretNotSet: "Ayarlı Değil",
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
      button: "Test E-postası Gönder",
      title: "Test E-postası Gönder",
      description: "Kayıtlı SMTP ayarlarıyla kısa bir ileti gönderir.",
      to: "Alıcı",
      submit: "Gönder",
      sent: (to: string) => `Test e-postası ${to} adresine gönderildi`,
    },
  },
})
