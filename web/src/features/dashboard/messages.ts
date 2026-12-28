import { defineMessages } from "@/i18n"

const plural = (n: number, one: string, many: string) =>
  `${n} ${n === 1 ? one : many}`

export const dashboardMessages = defineMessages({
  en: {
    title: "Overview",
    pageDescription:
      "Server status, what needs attention and the latest actions.",
    newSubscription: "New project",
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
    health: {
      title: "Server health",
      uptime: (text: string) => `Up ${text}`,
      load: "Load",
      loadValue: (load: string, cpus: number) =>
        `${load} on ${plural(cpus, "CPU", "CPUs")}`,
      memory: "Memory",
      swap: "Swap",
      disk: (mount: string) => `Disk ${mount}`,
      of: (used: string, total: string) => `${used} of ${total}`,
      diskValue: (used: string, free: string) => `${used} used, ${free} free`,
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
      lead: "Your server is ready. Create a plan, add a customer, then create the first project: its site, mail and databases are set up in one step.",
      own: {
        lead: "Your server is ready. Create your first project: its site, mail and databases are set up in one step.",
        description:
          "A domain and, if you like, a Git repository: Metrial deploys every push.",
        customers: {
          title: "Hosting for customers?",
          description:
            "Switch to Everything at the top left: customers and plans appear. You can switch back any time.",
          action: "Show customers and plans",
        },
      },
      skip: "Skip to dashboard",
      backToStart: "Get started",
      plan: {
        title: "Create a plan",
        description:
          "Limits and features a project gets: disk, domains, databases, mailboxes, PHP.",
        action: "New plan",
      },
      customer: {
        title: "Add a customer",
        description:
          "The person or company a project belongs to. They can get their own login.",
        action: "New customer",
      },
      subscription: {
        title: "Create the first project",
        description:
          "A domain for a customer, on a plan: Metrial creates its Linux user, web server config and site folder.",
        action: "New project",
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
      subscriptions: "Projects",
      customers: "Customers",
      domains: "Domains",
      databases: "Databases",
      certificates: "Certificates",
      certificatesFailing: (n: number) => `${n} failing`,
      certificatesExpiring: (n: number) => `${n} expiring within 14 days`,
      noSubscriptions: "No projects yet",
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
      newSubscription: "New project",
      newCustomer: "New customer",
      newPlan: "New plan",
      search: "Search everything",
    },
  },
  tr: {
    title: "Genel bakış",
    pageDescription: "Sunucunun durumu, dikkat gerektirenler ve son işlemler.",
    newSubscription: "Yeni proje",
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
    health: {
      title: "Sunucu durumu",
      uptime: (text: string) => `${text} çalışıyor`,
      load: "Yük",
      loadValue: (load: string, cpus: number) => `${cpus} CPU üzerinde ${load}`,
      memory: "Bellek",
      swap: "Takas",
      disk: (mount: string) => `Disk ${mount}`,
      of: (used: string, total: string) => `${used} / ${total}`,
      diskValue: (used: string, free: string) => `${used} dolu, ${free} boş`,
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
      lead: "Sunucun hazır. Bir paket oluştur, bir müşteri ekle, sonra ilk projeyi oluştur: sitesi, postası ve veritabanları tek adımda kurulur.",
      own: {
        lead: "Sunucun hazır. İlk projeni oluştur: sitesi, postası ve veritabanları tek adımda kurulur.",
        description:
          "Bir alan adı ve istersen bir Git deposu: Metrial her gönderdiğini yayına alır.",
        customers: {
          title: "Müşterilere de hizmet verecek misin?",
          description:
            "Sol üstten Tümü'ne geçince müşteriler ve paketler gelir. İstediğin zaman geri dönersin.",
          action: "Müşterileri ve paketleri göster",
        },
      },
      skip: "Panoya geç",
      backToStart: "Başlangıç",
      plan: {
        title: "Bir paket oluştur",
        description:
          "Projenin alacağı sınırlar ve özellikler: disk, alan adı, veritabanı, posta kutusu, PHP.",
        action: "Yeni paket",
      },
      customer: {
        title: "Bir müşteri ekle",
        description:
          "Projenin sahibi olan kişi ya da şirket. Kendi girişi de olabilir.",
        action: "Yeni müşteri",
      },
      subscription: {
        title: "İlk projeyi oluştur",
        description:
          "Bir pakete bağlı alan adı: Metrial Linux kullanıcısını, web sunucusu ayarını ve site klasörünü oluşturur.",
        action: "Yeni proje",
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
      subscriptions: "Projeler",
      customers: "Müşteriler",
      domains: "Alan adları",
      databases: "Veritabanları",
      certificates: "Sertifikalar",
      certificatesFailing: (n: number) => `${n} hatalı`,
      certificatesExpiring: (n: number) => `${n} tanesi 14 gün içinde bitiyor`,
      noSubscriptions: "Henüz proje yok",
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
      newSubscription: "Yeni proje",
      newCustomer: "Yeni müşteri",
      newPlan: "Yeni paket",
      search: "Her şeyi ara",
    },
  },
})
