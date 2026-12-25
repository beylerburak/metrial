import { defineMessages } from "@/i18n"

export const databasesMessages = defineMessages({
  en: {
    tab: "Databases",
    title: "Databases",
    pageDescription:
      "MariaDB/MySQL and PostgreSQL databases across all subscriptions.",
    description: "MariaDB/MySQL and PostgreSQL databases of this subscription.",
    usage: (used: number, max: number) =>
      max > 0
        ? `${used} of ${max} ${max === 1 ? "database" : "databases"}`
        : `${used} ${used === 1 ? "database" : "databases"} · unlimited`,
    search: "Search databases",
    emptyHero: {
      title: "No databases yet",
      description:
        "Create a MariaDB or PostgreSQL database with its own user and a generated password.",
    },
    add: "Add database",
    limitReached: "The plan's database limit is reached.",
    engines: { mysql: "MariaDB / MySQL", postgres: "PostgreSQL" },
    columns: {
      name: "Name",
      engine: "Engine",
      user: "User",
      size: "Size",
      subscription: "Subscription",
      createdAt: "Created",
    },
    sizeUnknown: "Unknown",
    empty: "No databases yet.",
    emptyPage: {
      title: "No databases yet",
      description:
        "Databases are created on a subscription's page and listed here.",
    },
    notConfigured: {
      lead: "No database server is set up.",
      description: "Add one to create databases.",
      action: "Set up database servers",
      customer: "Databases are not available on this server yet.",
    },
    enginesOff: {
      lead: "Some database servers are not set up.",
      description: (names: string[]) =>
        `${names.join(", ")} databases can't be created yet.`,
      action: "Set up database servers",
    },
    servers: {
      title: "Database servers",
      description:
        "The MariaDB/MySQL and PostgreSQL servers customer databases are created on.",
      empty: {
        title: "No database servers",
        description: "Database engines show up here once the panel knows them.",
      },
      columns: {
        engine: "Engine",
        status: "Status",
        address: "Address",
        version: "Version",
        databases: "Databases",
      },
      status: {
        ok: "Connected",
        error: "Error",
        unconfigured: "Not set up",
      },
      databasesCount: (n: number) =>
        n === 1 ? "1 database" : `${n} databases`,
      host: "Host",
      port: "Port",
      adminUser: "Admin user",
      adminUserHint: "An account that can create databases and users.",
      password: "Password",
      passwordSet: "Saved",
      passwordChange: "Change",
      passwordKeep: "Leave empty to keep the saved password.",
      fromEnvironment: "From the server environment",
      saveHint: "The connection is tested before saving.",
      test: "Test connection",
      configure: "Configure",
      configureTitle: (name: string) => `Configure ${name}`,
      save: "Save",
      remove: "Remove",
      saved: (name: string) => `${name} server saved`,
      cleared: (name: string) => `${name} server removed`,
      testOk: (name: string, version: string | null) =>
        version ? `${name} connected (${version})` : `${name} connected`,
      testFailed: (name: string, message: string | null) =>
        message ? `${name}: ${message}` : `${name} could not connect`,
      removeDialog: {
        title: (name: string) => `Remove the ${name} server`,
        description:
          "The saved settings are deleted. Databases of this engine stay on the server but can't be managed here until a server is set up again.",
        submit: "Remove",
      },
      change: {
        lead: (n: number, server: string) =>
          n === 1
            ? `1 customer database stays on ${server}.`
            : `${n} customer databases stay on ${server}.`,
        description:
          "Nothing is moved: the panel will no longer manage them. Copy their data to the new server first (SQL dump and import).",
        more: (n: number) => `and ${n} more`,
        confirm: (host: string) => `Type ${host} to change the server anyway`,
        inUse:
          "Customer databases are on the current server. Reopen the dialog to see them.",
      },
      removeChange: {
        title: (name: string) => `Remove the ${name} server anyway`,
        description: (server: string) =>
          `The server environment points at another server. These databases stay on ${server} and the panel will no longer manage them:`,
        confirm: (host: string) => `Type ${host} to confirm`,
        submit: "Remove anyway",
      },
      leftBehind: {
        toast: (n: number, server: string) =>
          n === 1
            ? `1 database stays on the old server ${server}`
            : `${n} databases stay on the old server ${server}`,
        names: (names: string[]) => names.join(", "),
      },
    },
    adminer: {
      open: { phpmyadmin: "Open in phpMyAdmin", pgweb: "Open in pgweb" },
      opening: {
        phpmyadmin: (name: string) => `Opening ${name} in phpMyAdmin…`,
        pgweb: (name: string) => `Opening ${name} in pgweb…`,
      },
      unavailable: {
        phpmyadmin: "phpMyAdmin is not available on this server yet.",
        pgweb: "pgweb is not available on this server yet.",
      },
      title: "Database web UI",
      description:
        "phpMyAdmin opens MariaDB databases and pgweb opens PostgreSQL databases. Each session is limited to one database.",
      status: {
        ready: "Ready",
        notInstalled: "Not installed",
        notRunning: "Not running",
        notSetUp: "Not set up",
      },
      pgwebNote: "Starts on demand, stops when idle",
      labels: {
        status: "Status",
        phpmyadmin: "phpMyAdmin",
        pgweb: "pgweb",
        session: "Session",
      },
      session: (seconds: number) => {
        const minutes = Math.max(1, Math.round(seconds / 60))
        return minutes === 1 ? "1 minute" : `${minutes} minutes`
      },
      notSetUp: {
        lead: "The database web UI is not installed.",
        description: "Run the installer again to add it.",
      },
    },
    extensions: {
      menu: "Extensions",
      title: "Extensions",
      description: (name: string) =>
        `PostgreSQL extensions for ${name}. Enabled extensions can be used by the database's own user.`,
      installed: "Enabled",
      notOnServer: "Not on server",
      enable: "Enable",
      disable: "Disable",
      enabled: (name: string) => `${name} enabled`,
      disabled: (name: string) => `${name} disabled`,
      disableTitle: (name: string) => `Disable ${name}?`,
      disableDescription: (name: string, db: string) =>
        `${name} is removed from ${db}. This is refused while columns, indexes or functions still use it.`,
      missingHint: (name: string) =>
        name === "vector"
          ? "pgvector is not installed on the database server (run the installer again with --with-pgvector)."
          : "Not installed on the database server.",
      descriptions: {
        vector: "Vector type and similarity search (pgvector)",
        pg_trgm: "Trigram text similarity and fast LIKE/ILIKE indexes",
        citext: "Case-insensitive text type",
        "uuid-ossp": "UUID generation functions",
        pgcrypto: "Cryptographic functions (hashing, encryption)",
        unaccent: "Text search dictionary that removes accents",
      } as Record<string, string>,
    },
    actions: {
      menu: (name: string) => `Actions for ${name}`,
      export: "Download SQL dump",
      import: "Import SQL file",
      password: "Change password",
      delete: "Delete",
    },
    created: (name: string) => `Database ${name} created`,
    deleted: (name: string) => `Database ${name} deleted`,
    imported: (name: string) => `SQL file imported into ${name}`,
    passwordChanged: "Password changed",
    createDialog: {
      title: "Add database",
      description:
        "Creates a database and a user with the same name and a generated password.",
      engine: "Engine",
      name: "Name",
      nameHint: "Lowercase letters, digits and _; the prefix is added for you.",
      invalid:
        "Use lowercase letters, digits and _ (start with a letter or digit).",
      conflict: "This name is taken or the plan's limit is reached.",
      submit: "Create",
    },
    credentials: {
      title: "Database credentials",
      description: "Use these details to connect your application.",
      onceLead: "Shown only once.",
      onceBody:
        "Copy the password now. It is not stored and cannot be shown again.",
      database: "Database",
      user: "User",
      password: "Password",
      engine: "Engine",
      copy: "Copy",
      copied: "Copied",
      done: "Done",
    },
    passwordDialog: {
      title: "Change password",
      description: (name: string) =>
        `A new password is generated for ${name}. Applications using the old one stop connecting until you update them.`,
      submit: "Change password",
    },
    importDialog: {
      title: "Import SQL file",
      description: (name: string) =>
        `Runs the statements in the file against ${name}, logged in as its own user. Existing tables may be changed.`,
      file: "SQL file",
      password: "Database password",
      passwordHint:
        "The password of the database user. Lost it? Change it first.",
      submit: "Import",
    },
    deleteDialog: {
      title: "Delete database",
      description: (name: string) =>
        `${name} and its user are dropped from the database server.`,
      consequences: [
        "All tables and data in the database",
        "The database user and its access",
      ],
      confirm: (name: string) => `Type ${name} to confirm`,
      submit: "Delete database",
    },
  },
  tr: {
    tab: "Veritabanları",
    title: "Veritabanları",
    pageDescription:
      "Tüm aboneliklerdeki MariaDB/MySQL ve PostgreSQL veritabanları.",
    description: "Bu aboneliğin MariaDB/MySQL ve PostgreSQL veritabanları.",
    usage: (used: number, max: number) =>
      max > 0
        ? `${max} veritabanından ${used} kullanılıyor`
        : `${used} veritabanı · sınırsız`,
    search: "Veritabanı ara",
    emptyHero: {
      title: "Henüz veritabanı yok",
      description:
        "Kendi kullanıcısı ve otomatik üretilen parolasıyla bir MariaDB ya da PostgreSQL veritabanı oluştur.",
    },
    add: "Veritabanı ekle",
    limitReached: "Paketin veritabanı sınırına ulaşıldı.",
    engines: { mysql: "MariaDB / MySQL", postgres: "PostgreSQL" },
    columns: {
      name: "Ad",
      engine: "Motor",
      user: "Kullanıcı",
      size: "Boyut",
      subscription: "Abonelik",
      createdAt: "Oluşturulma",
    },
    sizeUnknown: "Bilinmiyor",
    empty: "Henüz veritabanı yok.",
    emptyPage: {
      title: "Henüz veritabanı yok",
      description:
        "Veritabanları abonelik sayfasında oluşturulur ve burada listelenir.",
    },
    notConfigured: {
      lead: "Veritabanı sunucusu kurulu değil.",
      description: "Veritabanı oluşturmak için bir sunucu ekle.",
      action: "Veritabanı sunucularını kur",
      customer: "Veritabanları bu sunucuda henüz kullanılamıyor.",
    },
    enginesOff: {
      lead: "Bazı veritabanı sunucuları kurulu değil.",
      description: (names: string[]) =>
        `${names.join(", ")} veritabanları henüz oluşturulamaz.`,
      action: "Veritabanı sunucularını kur",
    },
    servers: {
      title: "Veritabanı sunucuları",
      description:
        "Müşteri veritabanlarının oluşturulduğu MariaDB/MySQL ve PostgreSQL sunucuları.",
      empty: {
        title: "Veritabanı sunucusu yok",
        description: "Panel veritabanı motorlarını tanıyınca burada görünür.",
      },
      columns: {
        engine: "Motor",
        status: "Durum",
        address: "Adres",
        version: "Sürüm",
        databases: "Veritabanları",
      },
      status: {
        ok: "Bağlı",
        error: "Hata",
        unconfigured: "Kurulu değil",
      },
      databasesCount: (n: number) => `${n} veritabanı`,
      host: "Sunucu",
      port: "Port",
      adminUser: "Yönetici kullanıcı",
      adminUserHint: "Veritabanı ve kullanıcı oluşturabilen bir hesap.",
      password: "Parola",
      passwordSet: "Kayıtlı",
      passwordChange: "Değiştir",
      passwordKeep: "Kayıtlı parolayı korumak için boş bırak.",
      fromEnvironment: "Sunucu ortamından",
      saveHint: "Kaydetmeden önce bağlantı denenir.",
      test: "Bağlantıyı dene",
      configure: "Yapılandır",
      configureTitle: (name: string) => `${name} yapılandır`,
      save: "Kaydet",
      remove: "Kaldır",
      saved: (name: string) => `${name} sunucusu kaydedildi`,
      cleared: (name: string) => `${name} sunucusu kaldırıldı`,
      testOk: (name: string, version: string | null) =>
        version ? `${name} bağlandı (${version})` : `${name} bağlandı`,
      testFailed: (name: string, message: string | null) =>
        message ? `${name}: ${message}` : `${name} bağlanamadı`,
      removeDialog: {
        title: (name: string) => `${name} sunucusunu kaldır`,
        description:
          "Kayıtlı ayarlar silinir. Bu motorun veritabanları sunucuda kalır ama yeniden bir sunucu kurulana kadar buradan yönetilemez.",
        submit: "Kaldır",
      },
      change: {
        lead: (n: number, server: string) =>
          `${n} müşteri veritabanı ${server} üzerinde kalır.`,
        description:
          "Hiçbir şey taşınmaz: panel bunları artık yönetmez. Önce verilerini yeni sunucuya kopyala (SQL dökümü ve içe aktarma).",
        more: (n: number) => `ve ${n} tane daha`,
        confirm: (host: string) =>
          `Sunucuyu yine de değiştirmek için ${host} yaz`,
        inUse:
          "Mevcut sunucuda müşteri veritabanları var. Görmek için pencereyi yeniden aç.",
      },
      removeChange: {
        title: (name: string) => `${name} sunucusunu yine de kaldır`,
        description: (server: string) =>
          `Sunucu ortamı başka bir sunucuyu gösteriyor. Bu veritabanları ${server} üzerinde kalır ve panel bunları artık yönetmez:`,
        confirm: (host: string) => `Onaylamak için ${host} yaz`,
        submit: "Yine de kaldır",
      },
      leftBehind: {
        toast: (n: number, server: string) =>
          `${n} veritabanı eski sunucu ${server} üzerinde kaldı`,
        names: (names: string[]) => names.join(", "),
      },
    },
    adminer: {
      open: { phpmyadmin: "phpMyAdmin'de aç", pgweb: "pgweb'de aç" },
      opening: {
        phpmyadmin: (name: string) => `${name} phpMyAdmin'de açılıyor…`,
        pgweb: (name: string) => `${name} pgweb'de açılıyor…`,
      },
      unavailable: {
        phpmyadmin: "phpMyAdmin bu sunucuda henüz kullanılamıyor.",
        pgweb: "pgweb bu sunucuda henüz kullanılamıyor.",
      },
      title: "Veritabanı web arayüzü",
      description:
        "MariaDB veritabanlarını phpMyAdmin, PostgreSQL veritabanlarını pgweb açar. Her oturum tek bir veritabanıyla sınırlıdır.",
      status: {
        ready: "Hazır",
        notInstalled: "Kurulu değil",
        notRunning: "Çalışmıyor",
        notSetUp: "Kurulmamış",
      },
      pgwebNote: "İstek gelince başlar, boştayken durur",
      labels: {
        status: "Durum",
        phpmyadmin: "phpMyAdmin",
        pgweb: "pgweb",
        session: "Oturum",
      },
      session: (seconds: number) =>
        `${Math.max(1, Math.round(seconds / 60))} dakika`,
      notSetUp: {
        lead: "Veritabanı web arayüzü kurulu değil.",
        description: "Eklemek için kurulum betiğini yeniden çalıştır.",
      },
    },
    extensions: {
      menu: "Eklentiler",
      title: "Eklentiler",
      description: (name: string) =>
        `${name} için PostgreSQL eklentileri. Etkin eklentileri veritabanının kendi kullanıcısı kullanabilir.`,
      installed: "Etkin",
      notOnServer: "Sunucuda yok",
      enable: "Etkinleştir",
      disable: "Devre dışı bırak",
      enabled: (name: string) => `${name} etkinleştirildi`,
      disabled: (name: string) => `${name} devre dışı bırakıldı`,
      disableTitle: (name: string) => `${name} devre dışı bırakılsın mı?`,
      disableDescription: (name: string, db: string) =>
        `${name}, ${db} veritabanından kaldırılır. Sütunlar, indeksler veya fonksiyonlar hâlâ kullanıyorsa reddedilir.`,
      missingHint: (name: string) =>
        name === "vector"
          ? "pgvector veritabanı sunucusunda kurulu değil (kurulum betiğini --with-pgvector ile yeniden çalıştır)."
          : "Veritabanı sunucusunda kurulu değil.",
      descriptions: {
        vector: "Vektör tipi ve benzerlik araması (pgvector)",
        pg_trgm: "Trigram metin benzerliği ve hızlı LIKE/ILIKE indeksleri",
        citext: "Büyük/küçük harf duyarsız metin tipi",
        "uuid-ossp": "UUID üretme fonksiyonları",
        pgcrypto: "Kriptografi fonksiyonları (özet, şifreleme)",
        unaccent: "Aksanları kaldıran metin arama sözlüğü",
      } as Record<string, string>,
    },
    actions: {
      menu: (name: string) => `${name} işlemleri`,
      export: "SQL yedeğini indir",
      import: "SQL dosyası içe aktar",
      password: "Parolayı değiştir",
      delete: "Sil",
    },
    created: (name: string) => `${name} veritabanı oluşturuldu`,
    deleted: (name: string) => `${name} veritabanı silindi`,
    imported: (name: string) => `SQL dosyası ${name} içine aktarıldı`,
    passwordChanged: "Parola değiştirildi",
    createDialog: {
      title: "Veritabanı ekle",
      description:
        "Bir veritabanı ve aynı adlı, parolası otomatik üretilen bir kullanıcı oluşturur.",
      engine: "Motor",
      name: "Ad",
      nameHint: "Küçük harf, rakam ve _; ön ek otomatik eklenir.",
      invalid: "Küçük harf, rakam ve _ kullan (harf ya da rakamla başlasın).",
      conflict: "Bu ad kullanılıyor ya da paketin sınırına ulaşıldı.",
      submit: "Oluştur",
    },
    credentials: {
      title: "Veritabanı bilgileri",
      description: "Uygulamanı bağlamak için bu bilgileri kullan.",
      onceLead: "Yalnızca bir kez gösterilir.",
      onceBody: "Parolayı şimdi kopyala. Saklanmaz ve tekrar gösterilemez.",
      database: "Veritabanı",
      user: "Kullanıcı",
      password: "Parola",
      engine: "Motor",
      copy: "Kopyala",
      copied: "Kopyalandı",
      done: "Tamam",
    },
    passwordDialog: {
      title: "Parolayı değiştir",
      description: (name: string) =>
        `${name} için yeni bir parola üretilir. Eski parolayı kullanan uygulamalar güncellenene kadar bağlanamaz.`,
      submit: "Parolayı değiştir",
    },
    importDialog: {
      title: "SQL dosyası içe aktar",
      description: (name: string) =>
        `Dosyadaki komutlar ${name} üzerinde, veritabanının kendi kullanıcısıyla çalıştırılır. Mevcut tablolar değişebilir.`,
      file: "SQL dosyası",
      password: "Veritabanı parolası",
      passwordHint:
        "Veritabanı kullanıcısının parolası. Unuttuysan önce değiştir.",
      submit: "İçe aktar",
    },
    deleteDialog: {
      title: "Veritabanını sil",
      description: (name: string) =>
        `${name} ve kullanıcısı veritabanı sunucusundan kaldırılır.`,
      consequences: [
        "Veritabanındaki tüm tablolar ve veriler",
        "Veritabanı kullanıcısı ve erişimi",
      ],
      confirm: (name: string) => `Onaylamak için ${name} yaz`,
      submit: "Veritabanını sil",
    },
  },
})
