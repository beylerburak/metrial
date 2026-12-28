import { defineRecordMessages } from "@/i18n"

const plural = (n: number, one: string, many: string) =>
  `${n} ${n === 1 ? one : many}`

export const dashboardMessages = defineRecordMessages((w) => ({
  en: {
    title: "Overview",
    pageDescription:
      "Server status, what needs attention and the latest actions.",
    newSubscription: `New ${w.Project}`,
    checklist: {
      title: "Finish Setting Up",
      progress: (done: number, total: number) => `${done} of ${total} done`,
      hide: "Hide",
      fix: "Fix",
      steps: {
        offsite_backup: {
          title: "Back Up Off This Server",
          hint: "Backups only live on this server's disk. Add an S3 or Google Drive destination.",
        },
        backup_plan: {
          title: "Schedule Backups",
          hint: "No backup plan runs yet. Create one so backups happen on their own.",
        },
        notification_channel: {
          title: "Get Alerts",
          hint: "Nobody is told when something fails. Add an email, webhook or Telegram channel.",
        },
        admin_2fa: {
          title: "Two-Factor Sign-In",
          hint: "Turn on two-factor sign-in for your admin account.",
        },
        panel_https: {
          title: "Serve the Panel over HTTPS",
          hint: "Give the panel a host name with a valid certificate.",
        },
        security_check: {
          title: "Security Check",
          hint: "The security score is below good. Work through the open items.",
        },
      } as Record<string, { title: string; hint: string }>,
    },
    health: {
      title: "Server Health",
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
        not_installed: "Not Installed",
        unknown: "Unknown",
      } as Record<string, string>,
      panel: (version: string, rss: string) =>
        `metrial ${version} · ${rss} memory`,
      build: (commit: string, date: string) =>
        `Commit ${commit} · Built ${date} UTC`,
      duration: { d: "d", h: "h", m: "m" },
    },
    home: {
      title: "Get Started with Metrial",
      lead: "Your server is ready. Create a plan, add a customer, then create the first subscription: its site, mail and databases are set up in one step.",
      own: {
        lead: "Your server is ready. Create your first project: its site, mail and databases are set up in one step.",
        description:
          "A domain and, if you like, a Git repository: Metrial deploys every push.",
        customers: {
          title: "Hosting for customers?",
          description:
            "Switch to Manage at the top left: customers and plans appear. You can switch back any time.",
          action: "Show Customers and Plans",
        },
      },
      skip: "Skip to Dashboard",
      backToStart: "Get Started",
      plan: {
        title: "Create a Plan",
        description:
          "Limits and features a subscription gets: disk, domains, databases, mailboxes, PHP.",
        action: "New Plan",
      },
      customer: {
        title: "Add a Customer",
        description:
          "The person or company a subscription belongs to. They can get their own login.",
        action: "New Customer",
      },
      subscription: {
        title: `Create the First ${w.Project}`,
        description:
          "A domain for a customer, on a plan: Metrial creates its Linux user, web server config and site folder.",
        action: `New ${w.Project}`,
      },
      done: "Done",
      search: "Search everything",
      status: (running: number, total: number) =>
        `Server is up · ${running} of ${total} services running`,
      statusUnknown: "Server is up",
      statusLink: "Server Health →",
    },
    tiles: {
      health: "Server Health",
      subscriptions: "Sites",
      customers: "Customers",
      domains: "Domains",
      databases: "Databases",
      certificates: "Certificates",
      certificatesFailing: (n: number) => `${n} failing`,
      certificatesExpiring: (n: number) => `${n} expiring within 14 days`,
      noSubscriptions: "No sites yet",
      servicesTitle: "Services",
      servicesDescription:
        "Web server, PHP, databases, mail and the panel itself",
      show: "Show",
      hide: "Hide",
      legend: {
        active: "Active",
        expiring: "Ending Soon",
        suspended: "Suspended",
        expired: "Expired",
      },
    },
    activity: { title: "Recent Activity", viewAll: "View All" },
    quick: {
      title: "Quick Actions",
      newSubscription: `New ${w.Project}`,
      newCustomer: "New Customer",
      newPlan: "New Plan",
      search: "Search everything",
    },
  },
  tr: {
    title: "Genel Bakış",
    pageDescription: "Sunucunun durumu, dikkat gerektirenler ve son işlemler.",
    newSubscription: `Yeni ${w.Proje}`,
    checklist: {
      title: "Kurulumu Tamamla",
      // Accusative suffix by the number's last vowel (bir'i, iki'si, üç'ü, ...); at most 7 steps.
      progress: (done: number, total: number) =>
        `${total} adımdan ${done}'${["ı", "i", "si", "ü", "ü", "i", "sı", "si"][done] ?? "i"} tamam`,
      hide: "Gizle",
      fix: "Düzelt",
      steps: {
        offsite_backup: {
          title: "Bu Sunucunun Dışına Yedekle",
          hint: "Yedekler yalnızca bu sunucunun diskinde duruyor. Bir S3 veya Google Drive hedefi ekle.",
        },
        backup_plan: {
          title: "Yedekleri Zamanla",
          hint: "Çalışan bir yedek planı yok. Yedekler kendiliğinden alınsın diye bir plan oluştur.",
        },
        notification_channel: {
          title: "Uyarı Al",
          hint: "Bir şey bozulduğunda kimseye haber gitmiyor. E-posta, webhook veya Telegram kanalı ekle.",
        },
        admin_2fa: {
          title: "İki Adımlı Giriş",
          hint: "Yönetici hesabın için iki adımlı girişi aç.",
        },
        panel_https: {
          title: "Paneli HTTPS ile Sun",
          hint: "Panele geçerli sertifikalı bir alan adı ver.",
        },
        security_check: {
          title: "Güvenlik Kontrolü",
          hint: "Güvenlik puanı iyi seviyenin altında. Açık maddeleri gider.",
        },
      } as Record<string, { title: string; hint: string }>,
    },
    health: {
      title: "Sunucu Durumu",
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
        not_installed: "Kurulu Değil",
        unknown: "Bilinmiyor",
      } as Record<string, string>,
      panel: (version: string, rss: string) =>
        `metrial ${version} · ${rss} bellek`,
      build: (commit: string, date: string) =>
        `Commit ${commit} · Derleme ${date} UTC`,
      duration: { d: "g", h: "sa", m: "dk" },
    },
    home: {
      title: "Metrial ile Başla",
      lead: "Sunucun hazır. Bir paket oluştur, bir müşteri ekle, sonra ilk aboneliği oluştur: sitesi, postası ve veritabanları tek adımda kurulur.",
      own: {
        lead: "Sunucun hazır. İlk projeni oluştur: sitesi, postası ve veritabanları tek adımda kurulur.",
        description:
          "Bir alan adı ve istersen bir Git deposu: Metrial her gönderdiğini yayına alır.",
        customers: {
          title: "Müşterilere de hizmet verecek misin?",
          description:
            "Sol üstten Yönetim'e geçince müşteriler ve paketler gelir. İstediğin zaman geri dönersin.",
          action: "Müşterileri ve Paketleri Göster",
        },
      },
      skip: "Panoya Geç",
      backToStart: "Başlangıç",
      plan: {
        title: "Bir Paket Oluştur",
        description:
          "Aboneliğin alacağı sınırlar ve özellikler: disk, alan adı, veritabanı, posta kutusu, PHP.",
        action: "Yeni Paket",
      },
      customer: {
        title: "Bir Müşteri Ekle",
        description:
          "Aboneliğin sahibi olan kişi ya da şirket. Kendi girişi de olabilir.",
        action: "Yeni Müşteri",
      },
      subscription: {
        title: `İlk ${w.Projeyi} Oluştur`,
        description:
          "Bir pakete bağlı alan adı: Metrial Linux kullanıcısını, web sunucusu ayarını ve site klasörünü oluşturur.",
        action: `Yeni ${w.Proje}`,
      },
      done: "Tamam",
      search: "Her şeyi ara",
      status: (running: number, total: number) =>
        `Sunucu çalışıyor · ${total} servisten ${running} tanesi açık`,
      statusUnknown: "Sunucu çalışıyor",
      statusLink: "Sunucu Durumu →",
    },
    tiles: {
      health: "Sunucu Durumu",
      subscriptions: "Siteler",
      customers: "Müşteriler",
      domains: "Alan Adları",
      databases: "Veritabanları",
      certificates: "Sertifikalar",
      certificatesFailing: (n: number) => `${n} hatalı`,
      certificatesExpiring: (n: number) => `${n} tanesi 14 gün içinde bitiyor`,
      noSubscriptions: "Henüz site yok",
      servicesTitle: "Servisler",
      servicesDescription:
        "Web sunucusu, PHP, veritabanları, posta ve panelin kendisi",
      show: "Göster",
      hide: "Gizle",
      legend: {
        active: "Aktif",
        expiring: "Süresi Yaklaşan",
        suspended: "Askıda",
        expired: "Süresi Dolmuş",
      },
    },
    activity: { title: "Son Etkinlikler", viewAll: "Tümünü Gör" },
    quick: {
      title: "Hızlı İşlemler",
      newSubscription: `Yeni ${w.Proje}`,
      newCustomer: "Yeni Müşteri",
      newPlan: "Yeni Paket",
      search: "Her şeyi ara",
    },
  },
}))
