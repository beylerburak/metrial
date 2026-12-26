import { defineMessages } from "@/i18n"

export const subscriptionsMessages = defineMessages({
  en: {
    title: "Subscriptions",
    platform: "Platform",
    platformHint: "Owned by the platform administrator",
    pageDescription: "Hosted sites, each with its own plan and system user.",
    add: "New subscription",
    empty: {
      title: "No subscriptions yet",
      description:
        "Open the first one by assigning a domain and a plan, for a customer or the platform.",
    },
    created: (domain: string) => `Subscription for ${domain} opened`,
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
      platform: "Platform",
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
        "Ceiling for what the subscription's containers and compose stacks may use.",
      title: "Container tier",
      fromPlan: (tier: string) => `${tier}, from the plan`,
      own: (tier: string) => `${tier}, set for this subscription`,
      change: "Change",
      dialogTitle: "Container tier",
      dialogDescription:
        "Override the plan's tier for this subscription only. Lowering it is refused while a stack or container needs more.",
      planDefault: (tier: string) => `Plan default (${tier})`,
      planDefaultUnknown: "Plan default",
      trustedNeedsPlatform:
        "Trusted is only for subscriptions the platform owns (no customer): a customer's containers stay rootless and confined.",
      trustedWarningLead: "Trusted runs without the sandbox.",
      trustedWarning:
        "Rootful Podman, unconfined seccomp and AppArmor, any capability and host devices. Use it only for the platform's own workloads; the server must run with METRIAL_CONTAINERS_TRUSTED=1. After that only admins can change the subscription; staff see its status.",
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
      title: "Subscription tags",
      description:
        "Tags group subscriptions in the list. A subscription can have several; it shows in each group.",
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
      sysUser: "System user",
      tags: "Tags",
      status: "Status",
      attention: "Attention",
      endsAt: "Ends",
      createdAt: "Opened",
    },
    forCustomer: {
      title: "Subscriptions",
      add: "New subscription",
      ends: (day: string) => `Ends ${day}`,
      noEnd: "No end date",
      empty: "No subscriptions yet. Open the first one for this customer.",
    },
    detail: {
      title: "Subscription",
      edit: "Edit",
      changeOwner: "Change owner…",
      renew: "Extend term",
      suspend: "Suspend",
      resume: "Resume",
      moreActions: "More actions",
      visitSite: "Visit site",
      delete: "Delete subscription",
      suspended: (domain: string) => `${domain} suspended`,
      resumed: (domain: string) => `${domain} resumed`,
      deleted: (domain: string) => `Subscription for ${domain} deleted`,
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
        title: "Hosting",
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
        title: "Delete subscription",
        description: (domain: string) =>
          `This permanently deletes ${domain}. It can't be undone.`,
        consequences: [
          "All site files and logs",
          "The system user",
          "All databases and their users",
          "The web server configuration",
        ],
        confirm: (domain: string) => `Type ${domain} to confirm`,
        submit: "Delete subscription",
      },
    },
    edit: {
      title: "Edit subscription",
      phpHint: "A live site switches to the new plan's PHP version right away.",
    },
    form: {
      title: "New subscription",
      submit: "Open subscription",
      duplicate: "This domain already belongs to another subscription.",
      domainSection: {
        title: "Domain",
        description:
          "The subscription's primary domain. Sites and email are served from it.",
      },
      domain: "Domain",
      domainPlaceholder: "example.com",
      domainHint:
        "Without www. Uppercase letters and a trailing dot are removed.",
      ownerSection: {
        title: "Owner and plan",
        description:
          "Who owns the subscription and which limits it starts with.",
      },
      customer: "Customer",
      customerPlaceholder: "Select a customer",
      noCustomer: "No customer (platform)",
      customerHint:
        "Without a customer the subscription is owned by the platform administrator.",
      plan: "Plan",
      planPlaceholder: "Select a plan",
      planEmpty: "Create a plan first.",
      termSection: {
        title: "Term",
        description:
          "After the last day the site is suspended automatically. You get a notification a week before.",
      },
      startsAt: "Starts",
      endsAt: "Ends (last day)",
      endsHint: "Leave empty for no end.",
      hostingSection: {
        title: "Hosting",
        description: "How the site is served.",
      },
      php: "PHP",
      phpHint:
        "Run .php files with the plan's PHP version. Static files are always served.",
    },
  },
  tr: {
    title: "Abonelikler",
    platform: "Platform",
    platformHint: "Platform yöneticisine ait",
    pageDescription:
      "Her biri kendi paketi ve sistem kullanıcısına sahip barındırılan siteler.",
    add: "Abonelik aç",
    empty: {
      title: "Henüz abonelik yok",
      description:
        "Bir müşteri ya da platform için domain ve paket bağlayarak ilk aboneliği aç.",
    },
    created: (domain: string) => `${domain} aboneliği açıldı`,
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
      platform: "Platform",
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
        "Aboneliğin konteynerlerinin ve compose yığınlarının kullanabileceklerinin üst sınırı.",
      title: "Konteyner seviyesi",
      fromPlan: (tier: string) => `${tier}, paketten`,
      own: (tier: string) => `${tier}, bu aboneliğe özel`,
      change: "Değiştir",
      dialogTitle: "Konteyner seviyesi",
      dialogDescription:
        "Paketin seviyesini yalnız bu abonelik için değiştir. Bir yığın veya konteyner daha fazlasını gerektiriyorsa düşürme reddedilir.",
      planDefault: (tier: string) => `Paket varsayılanı (${tier})`,
      planDefaultUnknown: "Paket varsayılanı",
      trustedNeedsPlatform:
        "Güvenilir seviye yalnız platformun kendi aboneliklerinde (müşterisiz) kullanılabilir: müşteri konteynerleri rootless ve kısıtlı kalır.",
      trustedWarningLead: "Güvenilir seviye sandbox olmadan çalışır.",
      trustedWarning:
        "Rootful Podman, kısıtsız seccomp ve AppArmor, her yetki ve sunucu cihazları. Yalnız platformun kendi iş yükleri için kullan; sunucu METRIAL_CONTAINERS_TRUSTED=1 ile çalışmalı. Sonrasında aboneliği yalnız yöneticiler değiştirebilir; ekip durumunu görür.",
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
      title: "Abonelik etiketleri",
      description:
        "Etiketler abonelikleri listede gruplar. Bir aboneliğin birkaç etiketi olabilir; her grupta görünür.",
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
      sysUser: "Sistem kullanıcısı",
      tags: "Etiketler",
      status: "Durum",
      attention: "Dikkat",
      endsAt: "Bitiş",
      createdAt: "Açılış",
    },
    forCustomer: {
      title: "Abonelikler",
      add: "Yeni abonelik",
      ends: (day: string) => `Bitiş ${day}`,
      noEnd: "Bitiş tarihi yok",
      empty: "Henüz abonelik yok. Bu müşteri için ilkini aç.",
    },
    detail: {
      title: "Abonelik",
      edit: "Düzenle",
      changeOwner: "Sahibini değiştir…",
      renew: "Süreyi uzat",
      suspend: "Askıya al",
      resume: "Devam ettir",
      moreActions: "Diğer işlemler",
      visitSite: "Siteyi aç",
      delete: "Aboneliği sil",
      suspended: (domain: string) => `${domain} askıya alındı`,
      resumed: (domain: string) => `${domain} yeniden yayında`,
      deleted: (domain: string) => `${domain} aboneliği silindi`,
      expiredNotice: (day: string) =>
        `Abonelik süresi ${day} tarihinde bittiği için site otomatik olarak askıya alındı. Yeniden yayına almak için bitiş tarihini uzat.`,
      expiringNotice: (day: string) =>
        `Abonelik süresi ${day} tarihinde bitiyor. Sonrasında site otomatik olarak askıya alınır.`,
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
        title: "Hosting",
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
        title: "Aboneliği sil",
        description: (domain: string) =>
          `${domain} kalıcı olarak silinir. Bu işlem geri alınamaz.`,
        consequences: [
          "Tüm site dosyaları ve günlükleri",
          "Sistem kullanıcısı",
          "Tüm veritabanları ve kullanıcıları",
          "Web sunucusu yapılandırması",
        ],
        confirm: (domain: string) => `Onaylamak için ${domain} yaz`,
        submit: "Aboneliği sil",
      },
    },
    edit: {
      title: "Aboneliği düzenle",
      phpHint: "Yayındaki site hemen yeni paketin PHP sürümüne geçer.",
    },
    form: {
      title: "Yeni abonelik",
      submit: "Aboneliği aç",
      duplicate: "Bu domain başka bir abonelikte kayıtlı.",
      domainSection: {
        title: "Alan adı",
        description:
          "Aboneliğin ana domaini. Site ve e-posta bu domain üzerinden açılır.",
      },
      domain: "Alan adı",
      domainPlaceholder: "ornek.com",
      domainHint: "www olmadan yaz. Büyük harf ve sondaki nokta temizlenir.",
      ownerSection: {
        title: "Sahip ve paket",
        description:
          "Aboneliğin kime ait olduğu ve hangi limitlerle açılacağı.",
      },
      customer: "Müşteri",
      customerPlaceholder: "Müşteri seç",
      noCustomer: "Müşteri yok (platform)",
      customerHint:
        "Müşteri seçilmezse abonelik platform yöneticisine ait olur.",
      plan: "Paket",
      planPlaceholder: "Paket seç",
      planEmpty: "Önce bir paket oluşturmalısın.",
      termSection: {
        title: "Süre",
        description:
          "Son günden sonra site otomatik olarak askıya alınır. Bir hafta önce bildirim gelir.",
      },
      startsAt: "Başlangıç",
      endsAt: "Bitiş (son gün)",
      endsHint: "Süresiz için boş bırak.",
      hostingSection: {
        title: "Hosting",
        description: "Sitenin nasıl sunulacağı.",
      },
      php: "PHP",
      phpHint:
        ".php dosyalarını paketteki PHP sürümüyle çalıştırır. Statik dosyalar her zaman sunulur.",
    },
  },
})
