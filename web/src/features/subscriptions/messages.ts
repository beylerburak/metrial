import { defineRecordMessages } from "@/i18n"

export const subscriptionsMessages = defineRecordMessages((w) => ({
  en: {
    title: w.Projects,
    pageDescription:
      "Your customers' sites, each with its own plan, limits and term.",
    customerPageDescription: "Your sites, each with its own plan and term.",
    summary: {
      title: "Project Summary",
      description: "How your projects are doing and what was deployed last.",
      groups: {
        live: "Live",
        deploying: "Deploying",
        attention: "Needs Attention",
        suspended: "Suspended",
      },
      projects: "Projects",
      showAll: "Show All Projects",
      latest: "Latest Deployments",
      latestDescription: "Across all your projects.",
    },
    own: {
      emptyTitle: "No projects yet",
      emptyDescription:
        "Give the first one a name. Connect a Git repository and every push goes live.",
      others: (n: number) =>
        n === 1
          ? "Your customers have 1 subscription."
          : `Your customers have ${n} subscriptions.`,
      showOthers: "Show Subscriptions",
      search: "Search by name, domain, repository, tag or system user",
      gitSection: {
        title: "Git",
        description:
          "Optional. Metrial deploys the site from this repository; you can also connect it later.",
      },
      name: "Name",
      namePlaceholder: "My App",
      nameOptional: (domain: string) => `Empty: it is called ${domain}.`,
      nameSection: {
        title: "Project Name",
        description: "What you see in the panel. You can change it any time.",
      },
      domainSection: {
        description:
          "Optional. The project also runs without one; add it when you want to open it to visitors.",
      },
      duplicate: "Another project already has this name or domain.",
      noDomain: "No domain yet",
      addDomain: "Add Domain",
      gitUrl: "Repository",
      gitUrlHint:
        "For a private repository you get a deploy key to add once the project exists.",
      gitBranch: "Branch",
      gitFailed: (reason: string) =>
        `The project was created, but its repository could not be connected: ${reason}`,
      kind: {
        title: "What Are You Publishing?",
        description:
          "The project opens with only what this needs. You can add the rest later.",
        container: {
          title: "Container App",
          description: "Runs from a Dockerfile, an image or a compose file.",
        },
        web: {
          title: "Node.js App or Static Site",
          description: "Next.js, Vite, Astro and the like, or plain files.",
        },
        php: {
          title: "PHP Site",
          description: "WordPress, Laravel and the like. Starts with PHP on.",
        },
      },
      limits: "Limits",
    },
    features: {
      add: "Add Feature",
      hint: "Each one gets its own tab. Hiding a tab turns nothing off.",
      inUse: "In use",
      items: {
        php: { name: "PHP", description: "Run .php files" },
        databases: {
          name: "Databases",
          description: "MySQL and PostgreSQL databases on this server",
        },
        mail: {
          name: "Mail",
          description: "Mailboxes on the project's domains",
        },
        cron: { name: "Cron", description: "Commands that run on a schedule" },
        terminal: {
          name: "Terminal",
          description: "SSH, SFTP and a web shell",
        },
        backups: {
          name: "Backups",
          description: "Take, restore and schedule backups",
        },
      },
    },
    limits: {
      title: "Resource Limits",
      change: "Change",
      memory: "Memory",
      cpu: "CPU",
      disk: "Disk",
      cpuUnit: "cores",
      cores: (n: string, one: boolean) => (one ? `${n} core` : `${n} cores`),
      usedOf: (used: string, limit: string) => `${used} of ${limit}`,
      usedUnlimited: (used: string) => `${used}, unlimited`,
      unlimited: "Unlimited",
      fromPlan: "From the Plan",
      ownValue: `Set for This ${w.Project}`,
      dialogHint: "An empty field means unlimited.",
      dialogHintPlan: `An empty field follows the plan. 0 means unlimited for this ${w.project}.`,
      hints: {
        memory: `Shared by everything the ${w.project} runs. 1024 MB = 1 GB.`,
        cpu: "1 = one full core, 0.5 = half a core.",
        disk: `The files in the ${w.project}'s home folder.`,
      },
      submit: "Save Limits",
      saved: (domain: string) => `Limits of ${domain} saved`,
    },
    add: `New ${w.Project}`,
    empty: {
      title: `No ${w.projects} yet`,
      description:
        "Open the first one for a customer, with a domain and a plan.",
      forCustomer: "They show up here once your provider opens one for you.",
    },
    ownProjects: {
      count: (n: number) =>
        n === 1
          ? "You also have 1 project of your own."
          : `You also have ${n} projects of your own.`,
      show: "Show My Projects",
    },
    moved: {
      toProject: (domain: string) =>
        `${domain} is now one of your own projects`,
      toSubscription: (domain: string, customer: string) =>
        `${domain} is now a subscription of ${customer}`,
    },
    created: (domain: string) => `${domain} created`,
    updated: (domain: string) => `${domain} saved`,
    actionsFor: (domain: string) => `Actions for ${domain}`,
    status: { active: "Active", suspended: "Suspended", expired: "Expired" },
    filter: {
      label: "Status",
      all: "All Statuses",
      active: "Active",
      expiring: "Ending Within 7 Days",
      suspended: "Suspended",
      expired: "Expired",
      plan: "Plan",
      customer: "Customer",
      php: "PHP",
      phpOn: "PHP On",
      phpOff: "PHP Off",
      attention: "Needs Attention",
      attentionAny: "Any Issue",
      attentionCritical: "Critical",
      attentionWarning: "Warnings Only",
    },
    attentionCell: {
      critical: (n: number) => (n === 1 ? "1 critical" : `${n} critical`),
      warning: (n: number) => (n === 1 ? "1 warning" : `${n} warnings`),
    },
    containerTier: {
      section: "Containers",
      sectionDescription: `Ceiling for what the ${w.project}'s containers and compose stacks may use.`,
      title: "Container Tier",
      fromPlan: (tier: string) => `${tier}, from the plan`,
      byDefault: (tier: string) => `${tier}, the default`,
      own: (tier: string) => `${tier}, set for this ${w.project}`,
      change: "Change",
      dialogTitle: "Container Tier",
      dialogDescription: `Override the plan's tier for this ${w.project} only. Lowering it is refused while a stack or container needs more.`,
      planDefault: (tier: string) => `Plan default (${tier})`,
      noPlanDefault: (tier: string) => `Default (${tier})`,
      dialogDescriptionNoPlan:
        "Lowering it is refused while a stack or container needs more.",
      planDefaultUnknown: "Plan Default",
      trustedNeedsPlatform: `Trusted is only for projects without a customer: a customer's containers stay rootless and confined.`,
      trustedWarningLead: "Trusted runs without the sandbox.",
      trustedWarning: `Rootful Podman, unconfined seccomp and AppArmor, any capability and host devices. Use it only for your own workloads; the server must run with METRIAL_CONTAINERS_TRUSTED=1. After that only admins can change the project; staff see its status.`,
      leftoversTitle: "What Stays in Place",
      leftoversHint:
        "These keep working and are not removed. Check that you trust them, along with its files and running processes.",
      leftoversNone:
        "No keys, jobs, apps or repositories are set up on it. Check its files and running processes.",
      leftoverKinds: {
        ssh_keys: "SSH Keys",
        ssh_password: "SSH/SFTP Password",
        git: "Git Repositories",
        cron: "Cron Jobs",
        apps: "Apps and Processes",
        stacks: "Compose Stacks",
        databases: "Databases",
        mailboxes: "Mailboxes",
        deployments: "Deployments",
      },
      submit: "Save Tier",
      saved: (domain: string) => `Container tier of ${domain} saved`,
    },
    adminOnly: {
      section: "Visibility",
      sectionDescription: `Who on the team sees this ${w.project}.`,
      title: "Admin Only",
      badge: "Admin Only",
      on: `For staff this ${w.project} does not exist.`,
      off: `Staff see this ${w.project} like any other.`,
      hide: "Hide from Staff",
      show: "Show to Staff",
      hideDescription: `It leaves every list, search and log staff see. Admins and automatic jobs are not affected.`,
      showDescription: `Staff see this ${w.project} again, with its history. Backups made while it was hidden stay hidden.`,
      leftoversHint:
        "These keep working and are not removed. Anyone who has one of these keys or passwords can still use it.",
      hidden: (name: string) => `${name} is now admin only`,
      shown: (name: string) => `Staff can see ${name} again`,
    },
    tags: {
      label: "Tags",
      none: "No Tag",
      filter: "Tag",
      edit: "Edit Tags",
      add: "Add Tags",
      title: `${w.Project} Tags`,
      description: `Tags group ${w.projects} in the list. A ${w.project} can have several; it shows in each group.`,
      placeholder: "Type a tag and press Enter",
      hint: "Lowercase letters, digits, - _ and . (1 to 40 characters, at most 20 tags).",
      invalid: (tag: string) =>
        `"${tag}" is not a valid tag: use lowercase letters, digits, - _ and . (up to 40 characters).`,
      tooMany: "At most 20 tags.",
      remove: (tag: string) => `Remove ${tag}`,
      submit: "Save",
      saved: (domain: string) => `Tags of ${domain} saved`,
    },
    search: "Search by domain, customer, plan, tag or system user",
    noEnd: "No End",
    endsIn: (days: number) =>
      days === 0
        ? "ends today"
        : days === 1
          ? "1 day left"
          : `${days} days left`,
    columns: {
      project: "Project",
      domain: "Domain",
      customer: "Customer",
      plan: "Plan",
      deployment: "Last Deployment",
      limits: "Limits",
      sysUser: "System User",
      tags: "Tags",
      status: "Status",
      attention: "Attention",
      endsAt: "Ends",
      createdAt: "Opened",
    },
    forCustomer: {
      title: w.Projects,
      add: `New ${w.Project}`,
      ends: (day: string) => `Ends ${day}`,
      noEnd: "No End Date",
      empty: `No ${w.projects} yet. Create the first one for this customer.`,
    },
    detail: {
      title: w.Project,
      tabs: {
        more: "More",
        deployments: "Deployments",
        services: "Services",
        env: "Environment Variables",
      },
      edit: "Edit",
      changeOwner: "Change owner…",
      giveToCustomer: "Give to a customer…",
      renew: "Extend Term",
      suspend: "Suspend",
      resume: "Resume",
      moreActions: "More Actions",
      visitSite: "Visit Site",
      delete: `Delete ${w.Project}`,
      suspended: (domain: string) => `${domain} suspended`,
      resumed: (domain: string) => `${domain} resumed`,
      deleted: (domain: string) => `${w.Project} for ${domain} deleted`,
      expiredNotice: (day: string) =>
        `The term ended on ${day}, so the site was suspended automatically. Extend the end date to serve it again.`,
      expiringNotice: (day: string) =>
        `The term ends on ${day}. The site is suspended automatically afterwards.`,
      summary: {
        plan: "Plan",
        sysUser: "System User",
        term: "Term",
        until: (day: string) => `Until ${day}`,
        started: "Term Started",
        opened: "Opened",
        noEndHint: "Runs until someone ends or suspends it",
      },
      hosting: {
        title: "Site",
        webAddress: "Web Address",
        docroot: "Document Root",
        copy: "Copy Path",
        copied: "Copied",
      },
      health: {
        label: "Health",
        certificate: "Certificate",
        backup: "Last Backup",
        uptime: "Uptime",
        disk: "Disk",
        php: "PHP",
        certValid: (days: number | null) =>
          days === null
            ? "Valid"
            : `Valid for ${days} ${days === 1 ? "day" : "days"}`,
        certExpiring: (days: number | null) =>
          days === 0
            ? "Expires today"
            : `Expires in ${days ?? 0} ${days === 1 ? "day" : "days"}`,
        certExpired: "Expired",
        certSelfSigned: "Self-Signed",
        certNone: "None",
        backupNever: "Never",
        backupFailed: "Failed",
        backupRunning: "Running",
        uptimePercent: (percent: number | null) =>
          percent === null
            ? "Waiting for the first check"
            : `${percent}% over 7 days`,
        uptimeDown: "Down",
        notMonitored: "Not Monitored",
        diskOf: (used: string, limit: string) => `${used} of ${limit}`,
        diskUsed: (used: string) => `${used} used`,
        diskUnknown: "Not measured yet",
        phpOff: "Off",
      },
      deleteDialog: {
        title: `Delete ${w.Project}`,
        description: (domain: string) =>
          `This permanently deletes ${domain}. It can't be undone.`,
        consequences: [
          "All site files and logs",
          "The system user",
          "All databases and their users",
          "The web server configuration",
        ],
        confirm: (domain: string) => `Type ${domain} to confirm`,
        submit: `Delete ${w.Project}`,
      },
    },
    edit: {
      title: `Edit ${w.Project}`,
      phpHint: "A live site switches to the new plan's PHP version right away.",
    },
    form: {
      title: `New ${w.Project}`,
      submit: `Create ${w.Project}`,
      duplicate: `This domain already belongs to another ${w.project}.`,
      domainSection: {
        title: "Domain",
        description: `The ${w.project}'s primary domain. Sites and email are served from it.`,
      },
      domain: "Domain",
      domainPlaceholder: "example.com",
      domainHint:
        "Without www. Uppercase letters and a trailing dot are removed.",
      ownerSection: {
        title: "Owner and Plan",
        description: `Who owns the ${w.project} and which limits it starts with.`,
      },
      customer: "Customer",
      customerPlaceholder: "Select a customer",
      customerEmpty: "Add a customer first.",
      noCustomer: "No Customer",
      customerHint:
        "Without a customer it is your own project and shows under My Projects.",
      plan: "Plan",
      planPlaceholder: "Select a plan",
      planEmpty: "Create a plan first.",
      noPlan: "No Plan",
      noPlanHint: `The ${w.project} follows no plan; set its limits on its own page.`,
      termSection: {
        title: "Term",
        description:
          "After the last day the site is suspended automatically. You get a notification a week before.",
      },
      startsAt: "Starts",
      endsAt: "Ends (Last Day)",
      endsHint: "Leave empty for no end.",
      hostingSection: {
        title: "Site",
        description: "How the site is served.",
      },
      php: "PHP",
      phpHint:
        "Runs .php files with the plan's PHP version. Static files are always served.",
    },
  },
  tr: {
    title: w.Projeler,
    pageDescription:
      "Müşterilerinin siteleri; her birinin kendi paketi, limitleri ve süresi var.",
    customerPageDescription:
      "Sitelerin; her birinin kendi paketi ve süresi var.",
    summary: {
      title: "Proje Özeti",
      description: "Projelerinin durumu ve son yayınlar.",
      groups: {
        live: "Yayında",
        deploying: "Yayınlanıyor",
        attention: "Dikkat Gerekiyor",
        suspended: "Askıda",
      },
      projects: "Projeler",
      showAll: "Tüm Projeleri Göster",
      latest: "Son Yayınlar",
      latestDescription: "Tüm projelerindeki yayınlar.",
    },
    own: {
      emptyTitle: "Henüz proje yok",
      emptyDescription:
        "İlkine bir ad ver. Git deposu bağlarsan her gönderdiğin değişiklik yayına çıkar.",
      others: (n: number) => `Müşterilerinin ${n} aboneliği var.`,
      showOthers: "Abonelikleri Göster",
      search: "Ad, alan adı, depo, etiket ya da sistem kullanıcısı ara",
      gitSection: {
        title: "Git",
        description:
          "İsteğe bağlı. Metrial siteyi bu depodan yayınlar; sonradan da bağlayabilirsin.",
      },
      name: "Ad",
      namePlaceholder: "Uygulamam",
      nameOptional: (domain: string) => `Boş bırakırsan adı ${domain} olur.`,
      nameSection: {
        title: "Proje Adı",
        description: "Panelde gördüğün ad. İstediğin zaman değiştirebilirsin.",
      },
      domainSection: {
        description:
          "İsteğe bağlı. Proje alan adı olmadan da çalışır; ziyaretçilere açmak istediğinde eklersin.",
      },
      duplicate: "Bu ad ya da alan adı başka bir projede kullanılıyor.",
      noDomain: "Henüz alan adı yok",
      addDomain: "Alan Adı Ekle",
      gitUrl: "Depo",
      gitUrlHint:
        "Özel depolar için proje oluşunca depoya ekleyeceğin bir dağıtım anahtarı verilir.",
      gitBranch: "Dal",
      gitFailed: (reason: string) =>
        `Proje oluşturuldu ama depo bağlanamadı: ${reason}`,
      kind: {
        title: "Ne Yayınlıyorsun?",
        description:
          "Proje yalnız buna gerekenlerle açılır. Kalanını sonradan ekleyebilirsin.",
        container: {
          title: "Konteyner Uygulaması",
          description:
            "Dockerfile, hazır imaj ya da compose dosyasıyla çalışır.",
        },
        web: {
          title: "Node.js Uygulaması ya da Statik Site",
          description: "Next.js, Vite, Astro ve benzerleri ya da düz dosyalar.",
        },
        php: {
          title: "PHP Sitesi",
          description: "WordPress, Laravel ve benzerleri. PHP açık başlar.",
        },
      },
      limits: "Limitler",
    },
    features: {
      add: "Özellik Ekle",
      hint: "Her biri kendi sekmesiyle gelir. Sekmeyi gizlemek hiçbir şeyi kapatmaz.",
      inUse: "Kullanımda",
      items: {
        php: { name: "PHP", description: ".php dosyalarını çalıştırır" },
        databases: {
          name: "Veritabanları",
          description: "Bu sunucuda MySQL ve PostgreSQL veritabanları",
        },
        mail: {
          name: "E-posta",
          description: "Projenin alan adlarında posta kutuları",
        },
        cron: {
          name: "Cron",
          description: "Belirli saatlerde çalışan komutlar",
        },
        terminal: {
          name: "Terminal",
          description: "SSH, SFTP ve tarayıcıda komut satırı",
        },
        backups: {
          name: "Yedekler",
          description: "Yedek al, geri yükle, takvime bağla",
        },
      },
    },
    limits: {
      title: "Kaynak Limitleri",
      change: "Değiştir",
      memory: "Bellek",
      cpu: "İşlemci",
      disk: "Disk",
      cpuUnit: "çekirdek",
      cores: (n: string) => `${n} çekirdek`,
      usedOf: (used: string, limit: string) => `${used} / ${limit}`,
      usedUnlimited: (used: string) => `${used}, sınırsız`,
      unlimited: "Sınırsız",
      fromPlan: "Paketten",
      ownValue: `Bu ${w.Projeye} Özel`,
      dialogHint: "Boş bırakılan alan sınırsızdır.",
      dialogHintPlan: `Boş bırakılan alan paketi izler. 0, bu ${w.proje} için sınırsız demektir.`,
      hints: {
        memory: `${w.Projenin} çalıştırdığı her şeyin toplamı. 1024 MB = 1 GB.`,
        cpu: "1 = tam bir çekirdek, 0.5 = yarım çekirdek.",
        disk: `${w.Projenin} ev klasöründeki dosyalar.`,
      },
      submit: "Limitleri Kaydet",
      saved: (domain: string) => `${domain} limitleri kaydedildi`,
    },
    add: `Yeni ${w.Proje}`,
    empty: {
      title: `Henüz ${w.proje} yok`,
      description: "İlkini bir müşteri için, alan adı ve paketle aç.",
      forCustomer: "Sağlayıcın senin için bir abonelik açınca burada görünür.",
    },
    ownProjects: {
      count: (n: number) => `Kendi ${n} projen de var.`,
      show: "Projelerimi Göster",
    },
    moved: {
      toProject: (domain: string) => `${domain} artık kendi projen`,
      toSubscription: (domain: string, customer: string) =>
        `${domain} artık ${customer} müşterisinin aboneliği`,
    },
    created: (domain: string) => `${domain} ${w.projesi} oluşturuldu`,
    updated: (domain: string) => `${domain} kaydedildi`,
    actionsFor: (domain: string) => `${domain} için işlemler`,
    status: { active: "Aktif", suspended: "Askıda", expired: "Süresi Doldu" },
    filter: {
      label: "Durum",
      all: "Tüm Durumlar",
      active: "Aktif",
      expiring: "7 Gün İçinde Bitenler",
      suspended: "Askıda",
      expired: "Süresi Dolanlar",
      plan: "Paket",
      customer: "Müşteri",
      php: "PHP",
      phpOn: "PHP Açık",
      phpOff: "PHP Kapalı",
      attention: "Dikkat Gerekenler",
      attentionAny: "Herhangi Bir Sorun",
      attentionCritical: "Kritik",
      attentionWarning: "Yalnızca Uyarılar",
    },
    attentionCell: {
      critical: (n: number) => `${n} kritik`,
      warning: (n: number) => `${n} uyarı`,
    },
    containerTier: {
      section: "Konteynerler",
      sectionDescription: `${w.Projenin} konteynerlerinin ve compose yığınlarının kullanabileceklerinin üst sınırı.`,
      title: "Konteyner Seviyesi",
      fromPlan: (tier: string) => `${tier}, paketten`,
      byDefault: (tier: string) => `${tier}, varsayılan`,
      own: (tier: string) => `${tier}, bu ${w.projeye} özel`,
      change: "Değiştir",
      dialogTitle: "Konteyner Seviyesi",
      dialogDescription: `Paketin seviyesini yalnız bu ${w.proje} için değiştir. Bir yığın veya konteyner daha fazlasını gerektiriyorsa düşürme reddedilir.`,
      planDefault: (tier: string) => `Paket varsayılanı (${tier})`,
      noPlanDefault: (tier: string) => `Varsayılan (${tier})`,
      dialogDescriptionNoPlan:
        "Bir yığın veya konteyner daha fazlasını gerektiriyorsa düşürme reddedilir.",
      planDefaultUnknown: "Paket Varsayılanı",
      trustedNeedsPlatform: `Güvenilir seviye yalnız müşterisiz projelerde kullanılabilir: müşteri konteynerleri rootless ve kısıtlı kalır.`,
      trustedWarningLead: "Güvenilir seviye sandbox olmadan çalışır.",
      trustedWarning: `Rootful Podman, kısıtsız seccomp ve AppArmor, her yetki ve sunucu cihazları. Yalnız kendi iş yüklerin için kullan; sunucu METRIAL_CONTAINERS_TRUSTED=1 ile çalışmalı. Sonrasında projeyi yalnız yöneticiler değiştirebilir; ekip durumunu görür.`,
      leftoversTitle: "Yerinde Kalanlar",
      leftoversHint:
        "Bunlar silinmez, çalışmaya devam eder. Dosyaları ve çalışan süreçleriyle birlikte güvendiğinden emin ol.",
      leftoversNone:
        "Üzerinde anahtar, görev, uygulama veya depo yok. Dosyalarını ve çalışan süreçlerini kontrol et.",
      leftoverKinds: {
        ssh_keys: "SSH Anahtarları",
        ssh_password: "SSH/SFTP Parolası",
        git: "Git Depoları",
        cron: "Zamanlanmış Görevler",
        apps: "Uygulamalar ve Süreçler",
        stacks: "Compose Yığınları",
        databases: "Veritabanları",
        mailboxes: "Posta Kutuları",
        deployments: "Dağıtımlar",
      },
      submit: "Seviyeyi Kaydet",
      saved: (domain: string) => `${domain} konteyner seviyesi kaydedildi`,
    },
    adminOnly: {
      section: "Görünürlük",
      sectionDescription: `Ekipten kimlerin bu ${w.projeyi} gördüğü.`,
      title: "Yalnız Yönetici",
      badge: "Yalnız Yönetici",
      on: `Bu ${w.proje} personel için yok.`,
      off: `Personel bu ${w.projeyi} diğerleri gibi görür.`,
      hide: "Personelden Gizle",
      show: "Personele Göster",
      hideDescription: `Personelin gördüğü her listeden, aramadan ve kayıttan çıkar. Yöneticiler ve otomatik işler etkilenmez.`,
      showDescription: `Personel bu ${w.projeyi} geçmişiyle birlikte yeniden görür. Gizliyken alınan yedekler gizli kalır.`,
      leftoversHint:
        "Bunlar silinmez, çalışmaya devam eder. Bu anahtar veya parolalardan birine sahip olan kullanmaya devam edebilir.",
      hidden: (name: string) => `${name} artık yalnız yöneticiye açık`,
      shown: (name: string) => `Personel ${name} projesini yeniden görebilir`,
    },
    tags: {
      label: "Etiketler",
      none: "Etiketsiz",
      filter: "Etiket",
      edit: "Etiketleri Düzenle",
      add: "Etiket Ekle",
      title: `${w.Proje} Etiketleri`,
      description: `Etiketler ${w.projeleri} listede gruplar. Bir ${w.projenin} birkaç etiketi olabilir; her grupta görünür.`,
      placeholder: "Bir etiket yaz ve Enter'a bas",
      hint: "Küçük harf, rakam, - _ ve . (1 ile 40 karakter, en fazla 20 etiket).",
      invalid: (tag: string) =>
        `"${tag}" geçerli bir etiket değil: küçük harf, rakam, - _ ve . kullan (en fazla 40 karakter).`,
      tooMany: "En fazla 20 etiket.",
      remove: (tag: string) => `${tag} etiketini kaldır`,
      submit: "Kaydet",
      saved: (domain: string) => `${domain} etiketleri kaydedildi`,
    },
    search: "Alan adı, müşteri, paket, etiket ya da sistem kullanıcısı ara",
    noEnd: "Süresiz",
    endsIn: (days: number) =>
      days === 0 ? "bugün bitiyor" : `${days} gün kaldı`,
    columns: {
      project: "Proje",
      domain: "Alan Adı",
      customer: "Müşteri",
      plan: "Paket",
      deployment: "Son Yayın",
      limits: "Limitler",
      sysUser: "Sistem Kullanıcısı",
      tags: "Etiketler",
      status: "Durum",
      attention: "Dikkat",
      endsAt: "Bitiş",
      createdAt: "Açılış",
    },
    forCustomer: {
      title: w.Projeler,
      add: `Yeni ${w.Proje}`,
      ends: (day: string) => `Bitiş ${day}`,
      noEnd: "Bitiş Tarihi Yok",
      empty: `Henüz ${w.proje} yok. Bu müşteri için ilkini oluştur.`,
    },
    detail: {
      title: w.Proje,
      tabs: {
        more: "Daha Fazla",
        deployments: "Yayınlar",
        services: "Servisler",
        env: "Ortam Değişkenleri",
      },
      edit: "Düzenle",
      changeOwner: "Sahibini değiştir…",
      giveToCustomer: "Müşteriye ver…",
      renew: "Süreyi Uzat",
      suspend: "Askıya Al",
      resume: "Devam Ettir",
      moreActions: "Diğer İşlemler",
      visitSite: "Siteyi Aç",
      delete: `${w.Projeyi} Sil`,
      suspended: (domain: string) => `${domain} askıya alındı`,
      resumed: (domain: string) => `${domain} yeniden yayında`,
      deleted: (domain: string) => `${domain} ${w.projesi} silindi`,
      expiredNotice: (day: string) =>
        `${w.Proje} süresi ${day} tarihinde bittiği için site otomatik olarak askıya alındı. Yeniden yayına almak için bitiş tarihini uzat.`,
      expiringNotice: (day: string) =>
        `${w.Proje} süresi ${day} tarihinde bitiyor. Sonrasında site otomatik olarak askıya alınır.`,
      summary: {
        plan: "Paket",
        sysUser: "Sistem Kullanıcısı",
        term: "Süre",
        until: (day: string) => `Bitiş ${day}`,
        started: "Süre Başlangıcı",
        opened: "Açılış",
        noEndHint: "Biri bitirene ya da askıya alana kadar sürer",
      },
      hosting: {
        title: "Site",
        webAddress: "Web Adresi",
        docroot: "Belge Kök Dizini",
        copy: "Yolu Kopyala",
        copied: "Kopyalandı",
      },
      health: {
        label: "Sağlık",
        certificate: "Sertifika",
        backup: "Son Yedek",
        uptime: "Erişilebilirlik",
        disk: "Disk",
        php: "PHP",
        certValid: (days: number | null) =>
          days === null ? "Geçerli" : `${days} gün geçerli`,
        certExpiring: (days: number | null) =>
          days === 0 ? "Bugün bitiyor" : `${days ?? 0} gün içinde bitiyor`,
        certExpired: "Süresi Doldu",
        certSelfSigned: "Kendinden İmzalı",
        certNone: "Yok",
        backupNever: "Hiç",
        backupFailed: "Başarısız",
        backupRunning: "Çalışıyor",
        uptimePercent: (percent: number | null) =>
          percent === null ? "İlk kontrol bekleniyor" : `7 günde %${percent}`,
        uptimeDown: "Erişilemiyor",
        notMonitored: "İzlenmiyor",
        diskOf: (used: string, limit: string) => `${used} / ${limit}`,
        diskUsed: (used: string) => `${used} kullanımda`,
        diskUnknown: "Henüz ölçülmedi",
        phpOff: "Kapalı",
      },
      deleteDialog: {
        title: `${w.Projeyi} Sil`,
        description: (domain: string) =>
          `${domain} kalıcı olarak silinir. Bu işlem geri alınamaz.`,
        consequences: [
          "Tüm site dosyaları ve günlükleri",
          "Sistem kullanıcısı",
          "Tüm veritabanları ve kullanıcıları",
          "Web sunucusu yapılandırması",
        ],
        confirm: (domain: string) => `Onaylamak için ${domain} yaz`,
        submit: `${w.Projeyi} Sil`,
      },
    },
    edit: {
      title: `${w.Projeyi} Düzenle`,
      phpHint: "Yayındaki site hemen yeni paketin PHP sürümüne geçer.",
    },
    form: {
      title: `Yeni ${w.Proje}`,
      submit: `${w.Projeyi} Oluştur`,
      duplicate: `Bu domain başka bir ${w.projede} kayıtlı.`,
      domainSection: {
        title: "Alan Adı",
        description: `${w.Projenin} ana domaini. Site ve e-posta bu domain üzerinden açılır.`,
      },
      domain: "Alan Adı",
      domainPlaceholder: "ornek.com",
      domainHint: "www olmadan yaz. Büyük harf ve sondaki nokta temizlenir.",
      ownerSection: {
        title: "Sahip ve Paket",
        description: `${w.Projenin} kime ait olduğu ve hangi limitlerle açılacağı.`,
      },
      customer: "Müşteri",
      customerPlaceholder: "Müşteri seç",
      customerEmpty: "Önce bir müşteri eklemelisin.",
      noCustomer: "Müşterisiz",
      customerHint:
        "Müşterisi olmayan kayıt senin kendi projendir, Projelerim'de görünür.",
      plan: "Paket",
      planPlaceholder: "Paket seç",
      planEmpty: "Önce bir paket oluşturmalısın.",
      noPlan: "Paketsiz",
      noPlanHint: `${w.Proje} bir paketi izlemez; limitlerini kendi sayfasından ayarla.`,
      termSection: {
        title: "Süre",
        description:
          "Son günden sonra site otomatik olarak askıya alınır. Bir hafta önce bildirim gelir.",
      },
      startsAt: "Başlangıç",
      endsAt: "Bitiş (Son Gün)",
      endsHint: "Süresiz için boş bırak.",
      hostingSection: {
        title: "Site",
        description: "Sitenin nasıl sunulacağı.",
      },
      php: "PHP",
      phpHint:
        ".php dosyalarını paketteki PHP sürümüyle çalıştırır. Statik dosyalar her zaman sunulur.",
    },
  },
}))
