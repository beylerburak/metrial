import { defineMessages } from "@/i18n"

const plural = (n: number, one: string, many: string) =>
  `${n} ${n === 1 ? one : many}`

export const dashboardMessages = defineMessages({
  en: {
    title: "Overview",
    pageDescription:
      "Server status, what needs attention and the latest actions.",
    newSubscription: "New subscription",
    checklist: {
      title: "Finish setting up",
      progress: (done: number, total: number) => `${done} of ${total} done`,
      hide: "Hide",
      fix: "Fix",
      steps: {
        offsite_backup: {
          title: "Back up off this server",
          hint: "Backups only live on this server's disk. Add an S3 or Google Drive destination.",
        },
        backup_plan: {
          title: "Schedule backups",
          hint: "No backup plan runs yet. Create one so backups happen on their own.",
        },
        notification_channel: {
          title: "Get alerts",
          hint: "Nobody is told when something fails. Add an email, webhook or Telegram channel.",
        },
        admin_2fa: {
          title: "Two-factor sign-in",
          hint: "Turn on two-factor sign-in for your admin account.",
        },
        panel_https: {
          title: "Serve the panel over https",
          hint: "Give the panel a host name with a valid certificate.",
        },
        security_check: {
          title: "Security check",
          hint: "The security score is below good. Work through the open items.",
        },
      } as Record<string, { title: string; hint: string }>,
    },
    kpi: {
      label: "Key figures",
      active: "Active subscriptions",
      activeHint: (suspended: number, expired: number) =>
        `${suspended} suspended · ${expired} expired`,
      expiring: "Terms ending soon",
      expiringHint: "Within 7 days",
      customers: "Customers",
      customersHint: (plans: number) => plural(plans, "plan", "plans"),
      domains: "Domains",
      domainsHint: (subscriptions: number) =>
        `Across ${plural(subscriptions, "subscription", "subscriptions")}`,
      certificates: "Certificates expiring",
      certificatesHint: (total: number) => `Within 14 days · ${total} total`,
      databases: "Databases",
      databasesHint: "MariaDB and PostgreSQL",
      needsAction: "Needs action",
      failing: (n: number) => `${n} failing`,
    },
    health: {
      title: "Server health",
      uptime: (text: string) => `Up ${text}`,
      load: "Load",
      loadValue: (load: string, cpus: number) =>
        `${load} · ${plural(cpus, "CPU", "CPUs")}`,
      memory: "Memory",
      swap: "Swap",
      disk: (mount: string) => `Disk ${mount}`,
      of: (used: string, total: string) => `${used} of ${total}`,
      diskValue: (used: string, free: string) => `${used} used · ${free} free`,
      high: "High",
      full: "Critical",
      services: "Services",
      noServices: "No services detected.",
      devMode: "Service states are read in system mode (METRIAL_SYSTEM=1).",
      states: {
        active: "Running",
        inactive: "Stopped",
        failed: "Failed",
        activating: "Starting",
        deactivating: "Stopping",
        reloading: "Reloading",
        not_installed: "Not installed",
        unknown: "Unknown",
      } as Record<string, string>,
      panel: (version: string, rss: string) =>
        `metrial ${version} · ${rss} memory`,
      build: (commit: string, date: string) =>
        `Commit ${commit} · Built ${date} UTC`,
      duration: { d: "d", h: "h", m: "m" },
    },
    home: {
      title: "Get started with Metrial",
      lead: "Your server is ready. Create a plan, add a customer, then open the first subscription: its site, mail and databases are set up in one step.",
      skip: "Skip to dashboard",
      backToStart: "Get started",
      plan: {
        title: "Create a hosting plan",
        description:
          "Limits and features a subscription gets: disk, domains, databases, mailboxes, PHP.",
        action: "New plan",
      },
      customer: {
        title: "Add a customer",
        description:
          "The person or company a subscription belongs to. They can get their own login.",
        action: "New customer",
      },
      subscription: {
        title: "Open the first subscription",
        description:
          "A domain on a plan: Metrial creates its Linux user, web server config and site folder.",
        action: "New subscription",
      },
      done: "Done",
      search: "Search everything",
      status: (running: number, total: number) =>
        `Server is up · ${running} of ${total} services running`,
      statusUnknown: "Server is up",
      statusLink: "Server health →",
    },
    tiles: {
      health: "Server health",
      subscriptions: "Subscriptions by status",
      noSubscriptions: "No subscriptions yet",
      servicesTitle: "Services",
      servicesDescription:
        "Web server, PHP, databases, mail and the panel itself",
      show: "Show",
      hide: "Hide",
      legend: {
        active: "Active",
        expiring: "Ending soon",
        suspended: "Suspended",
        expired: "Expired",
      },
    },
    activity: { title: "Recent activity", viewAll: "View all" },
    quick: {
      title: "Quick actions",
      newSubscription: "New subscription",
      newCustomer: "New customer",
      newPlan: "New plan",
      search: "Search everything",
    },
  },
  tr: {
    title: "Genel bakış",
    pageDescription: "Sunucunun durumu, dikkat gerektirenler ve son işlemler.",
    newSubscription: "Yeni abonelik",
    checklist: {
      title: "Kurulumu tamamla",
      // Accusative suffix by the number's last vowel (bir'i, iki'si, üç'ü, ...); at most 7 steps.
      progress: (done: number, total: number) =>
        `${total} adımdan ${done}'${["ı", "i", "si", "ü", "ü", "i", "sı", "si"][done] ?? "i"} tamam`,
      hide: "Gizle",
      fix: "Düzelt",
      steps: {
        offsite_backup: {
          title: "Bu sunucunun dışına yedekle",
          hint: "Yedekler yalnızca bu sunucunun diskinde duruyor. Bir S3 veya Google Drive hedefi ekle.",
        },
        backup_plan: {
          title: "Yedekleri zamanla",
          hint: "Çalışan bir yedek planı yok. Yedekler kendiliğinden alınsın diye bir plan oluştur.",
        },
        notification_channel: {
          title: "Uyarı al",
          hint: "Bir şey bozulduğunda kimseye haber gitmiyor. E-posta, webhook veya Telegram kanalı ekle.",
        },
        admin_2fa: {
          title: "İki adımlı giriş",
          hint: "Yönetici hesabın için iki adımlı girişi aç.",
        },
        panel_https: {
          title: "Paneli https ile sun",
          hint: "Panele geçerli sertifikalı bir alan adı ver.",
        },
        security_check: {
          title: "Güvenlik kontrolü",
          hint: "Güvenlik puanı iyi seviyenin altında. Açık maddeleri gider.",
        },
      } as Record<string, { title: string; hint: string }>,
    },
    kpi: {
      label: "Temel göstergeler",
      active: "Aktif abonelik",
      activeHint: (suspended: number, expired: number) =>
        `${suspended} askıda · ${expired} süresi dolmuş`,
      expiring: "Süresi yaklaşanlar",
      expiringHint: "7 gün içinde",
      customers: "Müşteri",
      customersHint: (plans: number) => `${plans} paket`,
      domains: "Alan adı",
      domainsHint: (subscriptions: number) => `${subscriptions} abonelikte`,
      certificates: "Süresi dolacak sertifika",
      certificatesHint: (total: number) => `14 gün içinde · toplam ${total}`,
      databases: "Veritabanı",
      databasesHint: "MariaDB ve PostgreSQL",
      needsAction: "İlgilen",
      failing: (n: number) => `${n} hatalı`,
    },
    health: {
      title: "Sunucu durumu",
      uptime: (text: string) => `${text} çalışıyor`,
      load: "Yük",
      loadValue: (load: string, cpus: number) => `${load} · ${cpus} CPU`,
      memory: "Bellek",
      swap: "Takas",
      disk: (mount: string) => `Disk ${mount}`,
      of: (used: string, total: string) => `${used} / ${total}`,
      diskValue: (used: string, free: string) => `${used} dolu · ${free} boş`,
      high: "Yüksek",
      full: "Kritik",
      services: "Servisler",
      noServices: "Servis bulunamadı.",
      devMode: "Servis durumları sistem modunda okunur (METRIAL_SYSTEM=1).",
      states: {
        active: "Çalışıyor",
        inactive: "Durdu",
        failed: "Hatalı",
        activating: "Başlıyor",
        deactivating: "Duruyor",
        reloading: "Yenileniyor",
        not_installed: "Kurulu değil",
        unknown: "Bilinmiyor",
      } as Record<string, string>,
      panel: (version: string, rss: string) =>
        `metrial ${version} · ${rss} bellek`,
      build: (commit: string, date: string) =>
        `Commit ${commit} · Derleme ${date} UTC`,
      duration: { d: "g", h: "sa", m: "dk" },
    },
    home: {
      title: "Metrial ile başla",
      lead: "Sunucun hazır. Bir paket oluştur, bir müşteri ekle, sonra ilk aboneliği aç: sitesi, postası ve veritabanları tek adımda kurulur.",
      skip: "Panoya geç",
      backToStart: "Başlangıç",
      plan: {
        title: "Bir barındırma paketi oluştur",
        description:
          "Aboneliğin alacağı sınırlar ve özellikler: disk, alan adı, veritabanı, posta kutusu, PHP.",
        action: "Yeni paket",
      },
      customer: {
        title: "Bir müşteri ekle",
        description:
          "Aboneliğin sahibi olan kişi ya da şirket. Kendi girişi de olabilir.",
        action: "Yeni müşteri",
      },
      subscription: {
        title: "İlk aboneliği aç",
        description:
          "Bir pakete bağlı alan adı: Metrial Linux kullanıcısını, web sunucusu ayarını ve site klasörünü oluşturur.",
        action: "Yeni abonelik",
      },
      done: "Tamam",
      search: "Her şeyi ara",
      status: (running: number, total: number) =>
        `Sunucu çalışıyor · ${total} servisten ${running} tanesi açık`,
      statusUnknown: "Sunucu çalışıyor",
      statusLink: "Sunucu durumu →",
    },
    tiles: {
      health: "Sunucu durumu",
      subscriptions: "Durumlarına göre abonelikler",
      noSubscriptions: "Henüz abonelik yok",
      servicesTitle: "Servisler",
      servicesDescription:
        "Web sunucusu, PHP, veritabanları, posta ve panelin kendisi",
      show: "Göster",
      hide: "Gizle",
      legend: {
        active: "Aktif",
        expiring: "Süresi yaklaşan",
        suspended: "Askıda",
        expired: "Süresi dolmuş",
      },
    },
    activity: { title: "Son etkinlikler", viewAll: "Tümünü gör" },
    quick: {
      title: "Hızlı işlemler",
      newSubscription: "Yeni abonelik",
      newCustomer: "Yeni müşteri",
      newPlan: "Yeni paket",
      search: "Her şeyi ara",
    },
  },
})
