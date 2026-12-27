import { defineMessages } from "@/i18n"

export const subscriptionsMessages = defineMessages({
  en: {
    title: "Projects",
    noCustomer: "No customer",
    noCustomerHint: "Not tied to a customer",
    pageDescription:
      "Every site on this server, each with its own system user and limits.",
    own: {
      pageDescription:
        "Your own sites, each with its own files, databases, mail and limits.",
      emptyDescription:
        "Create the first one with a domain. Connect a Git repository and every push goes live.",
      others: (n: number) =>
        n === 1
          ? "1 more project is in the Customers view."
          : `${n} more projects are in the Customers view.`,
      showOthers: "Switch to Customers",
      search: "Search by domain, repository, tag or system user",
      gitSection: {
        title: "Git",
        description:
          "Optional. Metrial deploys the site from this repository; you can also connect it later.",
      },
      gitUrl: "Repository",
      gitUrlHint:
        "For a private repository you get a deploy key to add once the project exists.",
      gitBranch: "Branch",
      gitFailed: (reason: string) =>
        `The project was created, but its repository could not be connected: ${reason}`,
      phpHint: "Runs .php files. Static files are always served.",
      limits: "Limits",
    },
    limits: {
      title: "Resource limits",
      change: "Change",
      memory: "Memory",
      cpu: "CPU",
      disk: "Disk",
      cpuUnit: "cores",
      cores: (n: string, one: boolean) => (one ? `${n} core` : `${n} cores`),
      usedOf: (used: string, limit: string) => `${used} of ${limit}`,
      usedUnlimited: (used: string) => `${used}, unlimited`,
      unlimited: "Unlimited",
      fromPlan: "From the plan",
      ownValue: "Set for this project",
      dialogHint: "An empty field means unlimited.",
      dialogHintPlan:
        "An empty field follows the plan. 0 means unlimited for this project.",
      hints: {
        memory: "Shared by everything the project runs. 1024 MB = 1 GB.",
        cpu: "1 = one full core, 0.5 = half a core.",
        disk: "The files in the project's home folder.",
      },
      submit: "Save limits",
      saved: (domain: string) => `Limits of ${domain} saved`,
    },
    add: "New project",
    empty: {
      title: "No projects yet",
      description:
        "Create the first one with a domain, for a customer or for yourself.",
    },
    created: (domain: string) => `${domain} created`,
    updated: (domain: string) => `${domain} saved`,
    actionsFor: (domain: string) => `Actions for ${domain}`,
    status: { active: "Active", suspended: "Suspended", expired: "Expired" },
    filter: {
      label: "Status",
      all: "All statuses",
      active: "Active",
      expiring: "Ending within 7 days",
      suspended: "Suspended",
      expired: "Expired",
      plan: "Plan",
      customer: "Customer",
      noCustomer: "No customer",
      php: "PHP",
      phpOn: "PHP on",
      phpOff: "PHP off",
      attention: "Needs attention",
      attentionAny: "Any issue",
      attentionCritical: "Critical",
      attentionWarning: "Warnings only",
    },
    attentionCell: {
      critical: (n: number) => (n === 1 ? "1 critical" : `${n} critical`),
      warning: (n: number) => (n === 1 ? "1 warning" : `${n} warnings`),
    },
    containerTier: {
      section: "Containers",
      sectionDescription:
        "Ceiling for what the project's containers and compose stacks may use.",
      title: "Container tier",
      fromPlan: (tier: string) => `${tier}, from the plan`,
      byDefault: (tier: string) => `${tier}, the default`,
      own: (tier: string) => `${tier}, set for this project`,
      change: "Change",
      dialogTitle: "Container tier",
      dialogDescription:
        "Override the plan's tier for this project only. Lowering it is refused while a stack or container needs more.",
      planDefault: (tier: string) => `Plan default (${tier})`,
      noPlanDefault: (tier: string) => `Default (${tier})`,
      dialogDescriptionNoPlan:
        "Lowering it is refused while a stack or container needs more.",
      planDefaultUnknown: "Plan default",
      trustedNeedsPlatform:
        "Trusted is only for projects without a customer: a customer's containers stay rootless and confined.",
      trustedWarningLead: "Trusted runs without the sandbox.",
      trustedWarning:
        "Rootful Podman, unconfined seccomp and AppArmor, any capability and host devices. Use it only for your own workloads; the server must run with METRIAL_CONTAINERS_TRUSTED=1. After that only admins can change the project; staff see its status.",
      leftoversTitle: "What stays in place",
      leftoversHint:
        "These keep working and are not removed. Check that you trust them, along with its files and running processes.",
      leftoversNone:
        "No keys, jobs, apps or repositories are set up on it. Check its files and running processes.",
      leftoverKinds: {
        ssh_keys: "SSH keys",
        ssh_password: "SSH/SFTP password",
        git: "Git repositories",
        cron: "Cron jobs",
        apps: "Apps and processes",
        stacks: "Compose stacks",
        databases: "Databases",
        mailboxes: "Mailboxes",
        deployments: "Deployments",
      },
      submit: "Save tier",
      saved: (domain: string) => `Container tier of ${domain} saved`,
    },
    tags: {
      label: "Tags",
      none: "No tag",
      filter: "Tag",
      edit: "Edit tags",
      add: "Add tags",
      title: "Project tags",
      description:
        "Tags group projects in the list. A project can have several; it shows in each group.",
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
    noEnd: "No end",
    endsIn: (days: number) =>
      days === 0
        ? "ends today"
        : days === 1
          ? "1 day left"
          : `${days} days left`,
    columns: {
      domain: "Domain",
      customer: "Customer",
      plan: "Plan",
      deployment: "Last deployment",
      limits: "Limits",
      sysUser: "System user",
      tags: "Tags",
      status: "Status",
      attention: "Attention",
      endsAt: "Ends",
      createdAt: "Opened",
    },
    forCustomer: {
      title: "Projects",
      add: "New project",
      ends: (day: string) => `Ends ${day}`,
      noEnd: "No end date",
      empty: "No projects yet. Create the first one for this customer.",
    },
    detail: {
      title: "Project",
      edit: "Edit",
      changeOwner: "Change owner…",
      giveToCustomer: "Give to a customer…",
      renew: "Extend term",
      suspend: "Suspend",
      resume: "Resume",
      moreActions: "More actions",
      visitSite: "Visit site",
      delete: "Delete project",
      suspended: (domain: string) => `${domain} suspended`,
      resumed: (domain: string) => `${domain} resumed`,
      deleted: (domain: string) => `Project for ${domain} deleted`,
      expiredNotice: (day: string) =>
        `The term ended on ${day}, so the site was suspended automatically. Extend the end date to serve it again.`,
      expiringNotice: (day: string) =>
        `The term ends on ${day}. The site is suspended automatically afterwards.`,
      summary: {
        plan: "Plan",
        sysUser: "System user",
        term: "Term",
        until: (day: string) => `Until ${day}`,
        started: "Term started",
        opened: "Opened",
        noEndHint: "Runs until someone ends or suspends it",
      },
      hosting: {
        title: "Site",
        webAddress: "Web address",
        docroot: "Document root",
        copy: "Copy path",
        copied: "Copied",
      },
      health: {
        label: "Health",
        certificate: "Certificate",
        backup: "Last backup",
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
        certSelfSigned: "Self-signed",
        certNone: "None",
        backupNever: "Never",
        backupFailed: "Failed",
        backupRunning: "Running",
        uptimePercent: (percent: number | null) =>
          percent === null
            ? "Waiting for the first check"
            : `${percent}% over 7 days`,
        uptimeDown: "Down",
        notMonitored: "Not monitored",
        diskOf: (used: string, limit: string) => `${used} of ${limit}`,
        diskUsed: (used: string) => `${used} used`,
        diskUnknown: "Not measured yet",
        phpOff: "Off",
      },
      deleteDialog: {
        title: "Delete project",
        description: (domain: string) =>
          `This permanently deletes ${domain}. It can't be undone.`,
        consequences: [
          "All site files and logs",
          "The system user",
          "All databases and their users",
          "The web server configuration",
        ],
        confirm: (domain: string) => `Type ${domain} to confirm`,
        submit: "Delete project",
      },
    },
    edit: {
      title: "Edit project",
      phpHint: "A live site switches to the new plan's PHP version right away.",
    },
    form: {
      title: "New project",
      submit: "Create project",
      duplicate: "This domain already belongs to another project.",
      domainSection: {
        title: "Domain",
        description:
          "The project's primary domain. Sites and email are served from it.",
      },
      domain: "Domain",
      domainPlaceholder: "example.com",
      domainHint:
        "Without www. Uppercase letters and a trailing dot are removed.",
      ownerSection: {
        title: "Owner and plan",
        description: "Who owns the project and which limits it starts with.",
      },
      customer: "Customer",
      customerPlaceholder: "Select a customer",
      noCustomer: "No customer",
      customerHint:
        "Without a customer it is your own project and shows under My projects.",
      plan: "Plan",
      planPlaceholder: "Select a plan",
      planEmpty: "Create a plan first.",
      noPlan: "No plan",
      noPlanHint:
        "The project follows no plan; set its limits on its own page.",
      termSection: {
        title: "Term",
        description:
          "After the last day the site is suspended automatically. You get a notification a week before.",
      },
      startsAt: "Starts",
      endsAt: "Ends (last day)",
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
    title: "Projeler",
    noCustomer: "Müşterisiz",
    noCustomerHint: "Bir müşteriye bağlı değil",
    pageDescription:
      "Bu sunucudaki bütün siteler; her birinin kendi sistem kullanıcısı ve limitleri var.",
    own: {
      pageDescription:
        "Kendi sitelerin; her birinin kendi dosyaları, veritabanları, postası ve limitleri var.",
      emptyDescription:
        "İlkini bir alan adıyla oluştur. Git deposu bağlarsan her gönderdiğin değişiklik yayına çıkar.",
      others: (n: number) => `${n} proje daha Müşteriler görünümünde.`,
      showOthers: "Müşteriler'e geç",
      search: "Alan adı, depo, etiket ya da sistem kullanıcısı ara",
      gitSection: {
        title: "Git",
        description:
          "İsteğe bağlı. Metrial siteyi bu depodan yayınlar; sonradan da bağlayabilirsin.",
      },
      gitUrl: "Depo",
      gitUrlHint:
        "Özel depolar için proje oluşunca depoya ekleyeceğin bir dağıtım anahtarı verilir.",
      gitBranch: "Dal",
      gitFailed: (reason: string) =>
        `Proje oluşturuldu ama depo bağlanamadı: ${reason}`,
      phpHint:
        ".php dosyalarını çalıştırır. Statik dosyalar her zaman sunulur.",
      limits: "Limitler",
    },
    limits: {
      title: "Kaynak limitleri",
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
      ownValue: "Bu projeye özel",
      dialogHint: "Boş bırakılan alan sınırsızdır.",
      dialogHintPlan:
        "Boş bırakılan alan paketi izler. 0, bu proje için sınırsız demektir.",
      hints: {
        memory: "Projenin çalıştırdığı her şeyin toplamı. 1024 MB = 1 GB.",
        cpu: "1 = tam bir çekirdek, 0.5 = yarım çekirdek.",
        disk: "Projenin ev klasöründeki dosyalar.",
      },
      submit: "Limitleri kaydet",
      saved: (domain: string) => `${domain} limitleri kaydedildi`,
    },
    add: "Yeni proje",
    empty: {
      title: "Henüz proje yok",
      description:
        "İlkini bir alan adıyla oluştur; bir müşteri için ya da kendin için.",
    },
    created: (domain: string) => `${domain} projesi oluşturuldu`,
    updated: (domain: string) => `${domain} kaydedildi`,
    actionsFor: (domain: string) => `${domain} için işlemler`,
    status: { active: "Aktif", suspended: "Askıda", expired: "Süresi doldu" },
    filter: {
      label: "Durum",
      all: "Tüm durumlar",
      active: "Aktif",
      expiring: "7 gün içinde bitenler",
      suspended: "Askıda",
      expired: "Süresi dolanlar",
      plan: "Paket",
      customer: "Müşteri",
      noCustomer: "Müşterisiz",
      php: "PHP",
      phpOn: "PHP açık",
      phpOff: "PHP kapalı",
      attention: "Dikkat gerekenler",
      attentionAny: "Herhangi bir sorun",
      attentionCritical: "Kritik",
      attentionWarning: "Yalnızca uyarılar",
    },
    attentionCell: {
      critical: (n: number) => `${n} kritik`,
      warning: (n: number) => `${n} uyarı`,
    },
    containerTier: {
      section: "Konteynerler",
      sectionDescription:
        "Projenin konteynerlerinin ve compose yığınlarının kullanabileceklerinin üst sınırı.",
      title: "Konteyner seviyesi",
      fromPlan: (tier: string) => `${tier}, paketten`,
      byDefault: (tier: string) => `${tier}, varsayılan`,
      own: (tier: string) => `${tier}, bu projeye özel`,
      change: "Değiştir",
      dialogTitle: "Konteyner seviyesi",
      dialogDescription:
        "Paketin seviyesini yalnız bu proje için değiştir. Bir yığın veya konteyner daha fazlasını gerektiriyorsa düşürme reddedilir.",
      planDefault: (tier: string) => `Paket varsayılanı (${tier})`,
      noPlanDefault: (tier: string) => `Varsayılan (${tier})`,
      dialogDescriptionNoPlan:
        "Bir yığın veya konteyner daha fazlasını gerektiriyorsa düşürme reddedilir.",
      planDefaultUnknown: "Paket varsayılanı",
      trustedNeedsPlatform:
        "Güvenilir seviye yalnız müşterisiz projelerde kullanılabilir: müşteri konteynerleri rootless ve kısıtlı kalır.",
      trustedWarningLead: "Güvenilir seviye sandbox olmadan çalışır.",
      trustedWarning:
        "Rootful Podman, kısıtsız seccomp ve AppArmor, her yetki ve sunucu cihazları. Yalnız kendi iş yüklerin için kullan; sunucu METRIAL_CONTAINERS_TRUSTED=1 ile çalışmalı. Sonrasında projeyi yalnız yöneticiler değiştirebilir; ekip durumunu görür.",
      leftoversTitle: "Yerinde kalanlar",
      leftoversHint:
        "Bunlar silinmez, çalışmaya devam eder. Dosyaları ve çalışan süreçleriyle birlikte güvendiğinden emin ol.",
      leftoversNone:
        "Üzerinde anahtar, görev, uygulama veya depo yok. Dosyalarını ve çalışan süreçlerini kontrol et.",
      leftoverKinds: {
        ssh_keys: "SSH anahtarları",
        ssh_password: "SSH/SFTP parolası",
        git: "Git depoları",
        cron: "Zamanlanmış görevler",
        apps: "Uygulamalar ve süreçler",
        stacks: "Compose yığınları",
        databases: "Veritabanları",
        mailboxes: "Posta kutuları",
        deployments: "Dağıtımlar",
      },
      submit: "Seviyeyi kaydet",
      saved: (domain: string) => `${domain} konteyner seviyesi kaydedildi`,
    },
    tags: {
      label: "Etiketler",
      none: "Etiketsiz",
      filter: "Etiket",
      edit: "Etiketleri düzenle",
      add: "Etiket ekle",
      title: "Proje etiketleri",
      description:
        "Etiketler projeleri listede gruplar. Bir projenin birkaç etiketi olabilir; her grupta görünür.",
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
      domain: "Alan adı",
      customer: "Müşteri",
      plan: "Paket",
      deployment: "Son yayın",
      limits: "Limitler",
      sysUser: "Sistem kullanıcısı",
      tags: "Etiketler",
      status: "Durum",
      attention: "Dikkat",
      endsAt: "Bitiş",
      createdAt: "Açılış",
    },
    forCustomer: {
      title: "Projeler",
      add: "Yeni proje",
      ends: (day: string) => `Bitiş ${day}`,
      noEnd: "Bitiş tarihi yok",
      empty: "Henüz proje yok. Bu müşteri için ilkini oluştur.",
    },
    detail: {
      title: "Proje",
      edit: "Düzenle",
      changeOwner: "Sahibini değiştir…",
      giveToCustomer: "Müşteriye ver…",
      renew: "Süreyi uzat",
      suspend: "Askıya al",
      resume: "Devam ettir",
      moreActions: "Diğer işlemler",
      visitSite: "Siteyi aç",
      delete: "Projeyi sil",
      suspended: (domain: string) => `${domain} askıya alındı`,
      resumed: (domain: string) => `${domain} yeniden yayında`,
      deleted: (domain: string) => `${domain} projesi silindi`,
      expiredNotice: (day: string) =>
        `Proje süresi ${day} tarihinde bittiği için site otomatik olarak askıya alındı. Yeniden yayına almak için bitiş tarihini uzat.`,
      expiringNotice: (day: string) =>
        `Proje süresi ${day} tarihinde bitiyor. Sonrasında site otomatik olarak askıya alınır.`,
      summary: {
        plan: "Paket",
        sysUser: "Sistem kullanıcısı",
        term: "Süre",
        until: (day: string) => `Bitiş ${day}`,
        started: "Süre başlangıcı",
        opened: "Açılış",
        noEndHint: "Biri bitirene ya da askıya alana kadar sürer",
      },
      hosting: {
        title: "Site",
        webAddress: "Web adresi",
        docroot: "Belge kök dizini",
        copy: "Yolu kopyala",
        copied: "Kopyalandı",
      },
      health: {
        label: "Sağlık",
        certificate: "Sertifika",
        backup: "Son yedek",
        uptime: "Erişilebilirlik",
        disk: "Disk",
        php: "PHP",
        certValid: (days: number | null) =>
          days === null ? "Geçerli" : `${days} gün geçerli`,
        certExpiring: (days: number | null) =>
          days === 0 ? "Bugün bitiyor" : `${days ?? 0} gün içinde bitiyor`,
        certExpired: "Süresi doldu",
        certSelfSigned: "Kendinden imzalı",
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
        title: "Projeyi sil",
        description: (domain: string) =>
          `${domain} kalıcı olarak silinir. Bu işlem geri alınamaz.`,
        consequences: [
          "Tüm site dosyaları ve günlükleri",
          "Sistem kullanıcısı",
          "Tüm veritabanları ve kullanıcıları",
          "Web sunucusu yapılandırması",
        ],
        confirm: (domain: string) => `Onaylamak için ${domain} yaz`,
        submit: "Projeyi sil",
      },
    },
    edit: {
      title: "Projeyi düzenle",
      phpHint: "Yayındaki site hemen yeni paketin PHP sürümüne geçer.",
    },
    form: {
      title: "Yeni proje",
      submit: "Projeyi oluştur",
      duplicate: "Bu domain başka bir projede kayıtlı.",
      domainSection: {
        title: "Alan adı",
        description:
          "Projenin ana domaini. Site ve e-posta bu domain üzerinden açılır.",
      },
      domain: "Alan adı",
      domainPlaceholder: "ornek.com",
      domainHint: "www olmadan yaz. Büyük harf ve sondaki nokta temizlenir.",
      ownerSection: {
        title: "Sahip ve paket",
        description: "Projenin kime ait olduğu ve hangi limitlerle açılacağı.",
      },
      customer: "Müşteri",
      customerPlaceholder: "Müşteri seç",
      noCustomer: "Müşterisiz",
      customerHint:
        "Müşterisiz proje senin kendi projendir, Projelerim'de görünür.",
      plan: "Paket",
      planPlaceholder: "Paket seç",
      planEmpty: "Önce bir paket oluşturmalısın.",
      noPlan: "Paketsiz",
      noPlanHint:
        "Proje bir paketi izlemez; limitlerini kendi sayfasından ayarla.",
      termSection: {
        title: "Süre",
        description:
          "Son günden sonra site otomatik olarak askıya alınır. Bir hafta önce bildirim gelir.",
      },
      startsAt: "Başlangıç",
      endsAt: "Bitiş (son gün)",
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
})
