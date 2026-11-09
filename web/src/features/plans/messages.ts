import { defineMessages } from "@/i18n"

export const plansMessages = defineMessages({
  en: {
    title: "Plans",
    pageDescription: "Resource limits you assign to subscriptions.",
    add: "Add plan",
    empty: {
      title: "No plans yet",
      description: "Create at least one plan before opening a subscription.",
    },
    created: (name: string) => `Plan ${name} created`,
    updated: (name: string) => `Plan ${name} saved`,
    deleted: (name: string) => `Plan ${name} deleted`,
    actionsFor: (name: string) => `Actions for ${name}`,
    columns: {
      name: "Plan",
      disk: "Disk",
      traffic: "Traffic",
      domains: "Domains",
      databases: "Databases",
      mailboxes: "Mailboxes",
      backups: "Backups",
      php: "PHP",
      tier: "Containers",
    },
    search: "Search plans",
    edit: {
      title: "Edit plan",
      phpHint:
        "Live subscriptions on this plan switch to the new version right away.",
    },
    deleteDialog: {
      title: "Delete plan",
      description: (name: string) =>
        `Delete the plan ${name}? A plan that subscriptions still use can't be deleted.`,
      submit: "Delete plan",
      inUse:
        "This plan is still used by subscriptions. Move them to another plan first.",
    },
    form: {
      title: "New plan",
      submit: "Create plan",
      duplicate: "A plan with this name already exists.",
      general: {
        title: "General",
        description: "The plan name customers see.",
      },
      name: "Plan name",
      namePlaceholder: "Starter",
      shell: "Shell access",
      none: "Disabled",
      sftp: "SFTP only",
      ssh: "SSH and terminal",
      resources: {
        title: "Resources",
        description: "Disk space and monthly traffic for the subscription. 0 = unlimited.",
      },
      disk: "Disk (GB)",
      traffic: "Traffic (GB)",
      limits: {
        title: "Limits",
        description: "Maximum number of items under a subscription, the main domain included. 0 = unlimited.",
      },
      domains: "Domains",
      databases: "Databases",
      mailboxes: "Mailboxes",
      php: "PHP version",
      phpHint: "Used by default for new sites.",
      phpNotInstalled: "not installed",
      phpUndetected:
        "No PHP-FPM version was detected on this server, so the common versions are listed.",
      processes: {
        title: "Cron jobs and apps",
        description:
          "Shared ceiling for everything the panel runs as the subscription's user. 0 = unlimited.",
      },
      cpu: "CPU (% of a core)",
      memory: "Memory (MB)",
      tasks: "Processes",
      containers: {
        title: "Containers",
        description:
          "What the subscription's containers and compose stacks may use.",
        tier: "Container tier",
        lowerHint:
          "Lowering the tier is refused while a subscription on this plan runs something that needs more.",
      },
      backups: {
        title: "Backups",
        description:
          "Local backups a subscription may keep. Creating one beyond the limit fails. 0 = unlimited.",
        count: "Max backups",
        size: "Max total size (MB)",
      },
    },
  },
  tr: {
    title: "Paketler",
    pageDescription: "Aboneliklere atadığın kaynak limitleri.",
    add: "Paket ekle",
    empty: {
      title: "Henüz paket yok",
      description: "Abonelik açmadan önce en az bir paket oluştur.",
    },
    created: (name: string) => `${name} paketi oluşturuldu`,
    updated: (name: string) => `${name} paketi kaydedildi`,
    deleted: (name: string) => `${name} paketi silindi`,
    actionsFor: (name: string) => `${name} için işlemler`,
    columns: {
      name: "Paket",
      disk: "Disk",
      traffic: "Trafik",
      domains: "Alan adı",
      databases: "Veritabanı",
      mailboxes: "E-posta",
      backups: "Yedek",
      php: "PHP",
      tier: "Konteyner",
    },
    search: "Paket ara",
    edit: {
      title: "Paketi düzenle",
      phpHint: "Bu paketteki aktif abonelikler hemen yeni sürüme geçer.",
    },
    deleteDialog: {
      title: "Paketi sil",
      description: (name: string) =>
        `${name} paketi silinsin mi? Aboneliklerin kullandığı bir paket silinemez.`,
      submit: "Paketi sil",
      inUse:
        "Bu paketi kullanan abonelikler var. Önce onları başka bir pakete taşı.",
    },
    form: {
      title: "Yeni paket",
      submit: "Paketi oluştur",
      duplicate: "Bu isimde bir paket zaten var.",
      general: {
        title: "Genel",
        description: "Paketin müşterilere görünen adı.",
      },
      name: "Paket adı",
      namePlaceholder: "Başlangıç",
      shell: "Kabuk erişimi",
      none: "Kapalı",
      sftp: "Yalnız SFTP",
      ssh: "SSH ve terminal",
      resources: {
        title: "Kaynaklar",
        description: "Aboneliğin kullanabileceği disk ve aylık trafik. 0 = sınırsız.",
      },
      disk: "Disk (GB)",
      traffic: "Trafik (GB)",
      limits: {
        title: "Limitler",
        description: "Abonelik altında açılabilecek en fazla kayıt sayısı (ana alan adı dahil). 0 = sınırsız.",
      },
      domains: "Alan adı",
      databases: "Veritabanı",
      mailboxes: "E-posta",
      php: "PHP sürümü",
      phpHint: "Yeni sitelerde varsayılan olarak kullanılır.",
      phpNotInstalled: "yüklü değil",
      phpUndetected:
        "Bu sunucuda PHP-FPM sürümü algılanamadı, bu yüzden bilinen sürümler listeleniyor.",
      processes: {
        title: "Cron görevleri ve uygulamalar",
        description:
          "Panelin abonelik kullanıcısıyla çalıştırdığı her şey için ortak üst sınır. 0 = sınırsız.",
      },
      cpu: "CPU (çekirdeğin %'si)",
      memory: "Bellek (MB)",
      tasks: "İşlem sayısı",
      containers: {
        title: "Konteynerler",
        description:
          "Aboneliğin konteynerlerinin ve compose yığınlarının kullanabilecekleri.",
        tier: "Konteyner seviyesi",
        lowerHint:
          "Bu paketteki bir abonelik daha fazlasını gerektiren bir şey çalıştırıyorsa seviye düşürülemez.",
      },
      backups: {
        title: "Yedekler",
        description:
          "Bir aboneliğin tutabileceği yerel yedekler. Limitin ötesinde yedek almak başarısız olur. 0 = sınırsız.",
        count: "En fazla yedek",
        size: "En fazla toplam boyut (MB)",
      },
    },
  },
})
