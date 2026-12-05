import { defineMessages } from "@/i18n"

const plural = (n: number, one: string, many: string) =>
  `${n} ${n === 1 ? one : many}`

export const dashboardMessages = defineMessages({
  en: {
    title: "Overview",
    pageDescription:
      "Server status, what needs attention and the latest actions.",
    newSubscription: "New subscription",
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
    attention: {
      title: "Needs attention",
      description: "Terms, certificates, backups, deployments and provisioning",
      allClear: "All clear",
      allClearHint: "Nothing needs your attention right now.",
      critical: "Critical",
      warning: "Warning",
      kinds: {
        "subscription.expiring": (days: number | null) =>
          days === 0
            ? "Term ends today"
            : `Term ends in ${plural(days ?? 0, "day", "days")}`,
        "subscription.expired": () => "Term ended, site suspended",
        "certificate.expiring": (days: number | null) =>
          `Certificate expires in ${plural(days ?? 0, "day", "days")}`,
        "certificate.expired": () => "Certificate expired",
        "certificate.renew_failed": () => "Certificate renewal failed",
        "deployment.failed": () => "Last deployment failed",
        "subscription.provision_failed": () => "Provisioning failed",
        "subscription.suspended": () => "Suspended",
        "backup.failed": () => "Last backup failed",
      } as Record<string, (days: number | null) => string>,
      other: "Needs a look",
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
    columns: {
      severity: "Severity",
      type: "Type",
      subject: "Subject",
      when: "When",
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
    attention: {
      title: "İlgilenmen gerekenler",
      description: "Süreler, sertifikalar, yedekler, dağıtımlar ve kurulum",
      allClear: "Her şey yolunda",
      allClearHint: "Şu an ilgilenmen gereken bir şey yok.",
      critical: "Kritik",
      warning: "Uyarı",
      kinds: {
        "subscription.expiring": (days: number | null) =>
          days === 0
            ? "Süre bugün bitiyor"
            : `Süre ${days ?? 0} gün içinde bitiyor`,
        "subscription.expired": () => "Süre doldu, site askıda",
        "certificate.expiring": (days: number | null) =>
          `Sertifika ${days ?? 0} gün içinde bitiyor`,
        "certificate.expired": () => "Sertifikanın süresi doldu",
        "certificate.renew_failed": () => "Sertifika yenilenemedi",
        "deployment.failed": () => "Son dağıtım başarısız",
        "subscription.provision_failed": () => "Kurulum başarısız",
        "subscription.suspended": () => "Askıda",
        "backup.failed": () => "Son yedek başarısız",
      } as Record<string, (days: number | null) => string>,
      other: "Göz atılmalı",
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
    columns: {
      severity: "Önem",
      type: "Tür",
      subject: "Konu",
      when: "Zaman",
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
