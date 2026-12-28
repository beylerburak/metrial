import { defineRecordMessages } from "@/i18n"

export const appsMessages = defineRecordMessages((w) => ({
  en: {
    title: "Runtime",
    empty: "No domains yet.",
    description:
      "What each domain runs: static files, PHP, or a Node.js app behind nginx.",
    columns: {
      domain: "Domain",
      runtime: "Runtime",
      state: "State",
      port: "Port",
      actions: "Actions",
    },
    sites: {
      title: "Sites",
      description:
        "What each domain runs: its files, a Node.js app, a container, or a service of a stack.",
      site: "Site",
      runs: "Runs",
    },
    runtimes: {
      static: "Static",
      php: "PHP",
      node: "Node.js",
      container: "Container",
    },
    runtimeHints: {
      static: "Files from the document root only; .php is not executed.",
      php: `Files plus PHP through the ${w.project}'s PHP-FPM pool.`,
      node: "A long-running app started by the panel; nginx proxies to it (WebSockets included).",
      container: `A rootless Podman container run as the ${w.project}'s user; nginx proxies to it.`,
    },
    stackBadge: (name: string) => `Stack ${name}`,
    stackPaths: (n: number) => (n === 1 ? "+1 path" : `+${n} paths`),
    stackNote: {
      description: "Served by a compose stack.",
      lead: (stack: string) => `This domain is served by stack ${stack}.`,
      body: (service: string, port: number) =>
        `Requests go to ${service}:${port}. Change the route in the Stacks section; node and container settings don't apply.`,
    },
    containersOff:
      "Containers are not installed on this server (run the installer again with --containers).",
    phpOff: `PHP is off for this ${w.project}, so files are served as static.`,
    states: {
      active: "Running",
      activating: "Starting",
      deactivating: "Stopping",
      inactive: "Stopped",
      failed: "Failed",
      reloading: "Reloading",
      installed: "Configured",
      notInstalled: "Not Installed",
    } as Record<string, string>,
    devHint: "No systemd here (dev mode): live state is unavailable.",
    uptime: (text: string) => `up ${text}`,
    restarts: (n: number) => (n === 1 ? "1 restart" : `${n} restarts`),
    actions: {
      configure: "Configure",
      start: "Start",
      stop: "Stop",
      restart: "Restart",
      logs: "Logs",
      more: "Actions",
    },
    saved: "Runtime saved",
    controlled: {
      start: "App started",
      stop: "App stopped",
      restart: "App restarted",
    },
    peek: {
      title: (domain: string) => `Runtime · ${domain}`,
      runtimeSection: {
        title: "Runtime",
        description: "Changing it rewrites the domain's web server config.",
      },
      runtime: "Runtime",
      appSection: {
        title: "App",
        description: `Runs as the ${w.project}'s user, inside the plan's CPU and memory limits. Listen on $PORT (HOST is 127.0.0.1).`,
      },
      command: "Start Command",
      commandHint: "Shell command, e.g. npm start or node server.js.",
      workdir: "Working Directory",
      workdirHint: (home: string) =>
        `Relative to ${home}. "." is the ${w.project} home.`,
      port: "Port",
      portAssigned: "Assigned when saved.",
      staticFallback: "Serve Static Files First",
      staticFallbackHint:
        "Existing files in the document root are served by nginx; everything else goes to the app.",
      nodeMemoryLimit: "Memory Limit (MiB)",
      nodeMemoryLimitHint: `Optional, 16 or more. Applies to the app and to each extra process on top of the ${w.project}'s limit. Empty means only the ${w.project}'s limit applies.`,
      nodeMemoryPlaceholder: "No extra limit",
      restartOnDeploy: "Restart After Git Deploy",
      restartOnDeployHint: `Restarts the app when a deployment of this ${w.project} succeeds.`,
      envSection: {
        title: "Environment Variables",
        description:
          "Stored for the app only, never in the action log. Secret values cannot be read back.",
      },
      envKey: "Name",
      envValue: "Value",
      secret: "Secret",
      secretKept: "Saved · leave empty to keep",
      addVar: "Add",
      revealValue: "Show Value",
      hideValue: "Hide Value",
      copyValue: "Copy Value",
      copiedValue: "Copied",
      noVars: "No variables yet.",
      removeVar: (key: string) => `Remove ${key || "variable"}`,
      statusSection: "Status",
      source: "Source",
      sourceBuild: "Build from Dockerfile",
      sourceImage: "Registry Image",
      sourceSummaryBuild: (context: string, dockerfile: string) =>
        `Dockerfile ${dockerfile} in ${context}`,
      containerSection: {
        title: "Container",
        description:
          "Saving builds the image (or pulls it) and restarts the container; this can take a while. The app must listen on $PORT.",
      },
      sourceLabel: "Image Source",
      context: "Build Context",
      contextHint: (home: string) =>
        `Empty: the site's document root, where its git deploy puts the live release (a deploy or rollback rebuilds the image). Otherwise a folder relative to ${home}.`,
      dockerfile: "Dockerfile",
      dockerfileHint: "Path relative to the build context.",
      image: "Image",
      imageHint: "Registry references only (no local paths or tarballs).",
      containerPort: "Container Port",
      containerPortHint:
        "The port the app listens on inside the container; it is passed as $PORT.",
      memoryLimit: "Memory Limit (MiB)",
      memoryLimitHint: `Optional. Empty means only the ${w.project}'s limit applies.`,
      memoryPlaceholder: "No extra limit",
      securitySection: {
        title: "Capabilities and Devices",
        description:
          "Extra privileges inside the container. What you add decides the container tier it needs.",
      },
      tierNeeded: "Needed Tier",
      tierCeiling: `${w.Project} Tier`,
      capAdd: "Added Capabilities",
      capAddHint: (standard: string, extended: string) =>
        `Comma-separated. Standard: ${standard}. Extended adds ${extended}. Anything else needs Trusted.`,
      devices: "Devices",
      devicesHint:
        "Comma-separated HOST[:CONTAINER[:PERMS]]. Extended allows /dev/net/tun and /dev/fuse at their own path; other devices need Trusted.",
      unmask: "Unmask /proc and /sys",
      unmaskHint:
        "For nested Podman and sandboxes that mount a fresh /proc. Needs Extended.",
      volumesSection: {
        title: "Persistent Folders",
        description: `Folders in the ${w.project} home mounted into the container, so data survives rebuilds.`,
      },
      volumeName: "Name",
      volumePath: "Folder Under Home",
      volumeTarget: "Path in Container",
      noVolumes: "No persistent folders yet.",
      addVolume: "Add",
      removeVolume: (name: string) => `Remove ${name || "folder"}`,
      restartOnDeployContainerHint: `Rebuilds and restarts the container after a git deployment of this ${w.project} succeeds.`,
      state: "State",
      pid: "PID",
      memory: "Memory",
      uptime: "Uptime",
      restartsLabel: "Restarts",
      upstream: "Upstream",
      servingSection: {
        title: "Serving",
        description:
          "How nginx maps paths to files, extra response headers and browser caching.",
      },
      urlMode: "URL Mode",
      urlModes: { files: "Files", clean_urls: "Clean URLs", spa: "SPA" },
      urlModeHints: {
        files: "Paths map to files and folders; anything else is a 404.",
        clean_urls: "/about also serves about.html.",
        spa: "Unknown paths serve /index.html, for single-page apps.",
      },
      spaStaticOnly: "SPA fallback needs the Static runtime.",
      assetCache: "Cache Assets in Browsers",
      assetCacheHint:
        "Images and fonts for 1 year, CSS and JavaScript for 7 days. Use file names that change with each build.",
      headersSection: {
        title: "Response Headers",
        description:
          "Added to every response, errors and assets included. Replaces the same header from HSTS or Security.",
      },
      headerName: "Header",
      headerValue: "Value",
      headerPick: "Choose a Header",
      addHeader: "Add Header",
      noHeaders: "No extra headers.",
      removeHeader: (name: string) => `Remove ${name || "header"}`,
    },
    processes: {
      title: "Processes",
      description:
        "Extra processes next to the app: they share its variables, run as the same user, and run only while the app runs.",
      add: "Add Process",
      count: (n: number) => (n === 1 ? "+1 process" : `+${n} processes`),
      empty: "No extra processes",
      emptyHint:
        "Add a worker that runs next to the web app, or a second server (e.g. an API) reached through a path such as /api/.",
      columns: {
        process: "Process",
        routes: "Port & Routes",
        state: "State",
      },
      noPort: "No Port",
      strip: "Strip",
      stripTitle:
        "The prefix is removed before the request reaches the process.",
      exactTitle: "Exact path: only this path, not the ones under it.",
      wanted: { running: "Should Run", stopped: "Stopped Manually" },
      appStopped: "Starts with the App",
      menu: (name: string) => `Actions for ${name}`,
      edit: "Edit",
      remove: "Remove",
      saved: (name: string) => `Process ${name} saved`,
      removed: (name: string) => `Process ${name} removed`,
      controlled: {
        start: (name: string) => `Process ${name} started`,
        stop: (name: string) => `Process ${name} stopped`,
        restart: (name: string) => `Process ${name} restarted`,
      },
      dialog: {
        addTitle: "Add Process",
        editTitle: (name: string) => `Edit process ${name}`,
        description: `Runs as the ${w.project}'s user with the app's variables, and starts and stops with the app.`,
        name: "Name",
        nameHint:
          "Lowercase letters, digits and dashes, starting with a letter. Cannot be changed later.",
        command: "Command",
        commandHint: "Shell command, e.g. node worker.js or npm run api.",
        workdir: "Working Directory",
        workdirHint: (dir: string) =>
          `Empty uses the app's directory (${dir}).`,
        ownPort: "Own Port",
        ownPortHint:
          "The panel assigns a port and sets $PORT. Needed for routes.",
        routes: "Routes",
        routesHint:
          "Requests under these paths go to this process instead of the app: /api/ or /api (also /api/..., not /apiary). Exact matches only that path, e.g. /health.",
        routesNeedPort: "Turn on Own port to route paths to this process.",
        routePath: "Path",
        stripPrefix: "Strip Prefix",
        exact: "Exact",
        exactHint: "Exact path only; no strip prefix.",
        addRoute: "Add Route",
        removeRoute: (path: string) => `Remove route ${path}`,
        env: "Environment Variables",
        envHint:
          "Added to the app's variables; the same name overrides the app's value.",
        save: "Save",
        create: "Add Process",
      },
      removeDialog: {
        title: (name: string) => `Remove process ${name}?`,
        description:
          "The process is stopped and its service removed. The app keeps running.",
        consequences: (unit: string) => [
          `The ${unit} service is stopped and deleted.`,
          "Its own variables and routes are deleted.",
        ],
        confirm: (name: string) => `Type ${name} to confirm`,
        submit: "Remove Process",
      },
    },
    logs: {
      title: (domain: string) => `Logs · ${domain}`,
      processTitle: (name: string, domain: string) =>
        `Logs · ${name} · ${domain}`,
      processDescription: "Latest lines from the process's journal.",
      description: "Latest lines from the app's journal.",
      refresh: "Refresh",
      empty: "No log lines yet.",
      emptyHint:
        "Logs are read from the systemd journal on the server (empty in dev mode).",
    },
  },
  tr: {
    title: "Çalışma Ortamı",
    empty: "Henüz domain yok.",
    description:
      "Her alan adının ne çalıştırdığı: statik dosyalar, PHP ya da nginx arkasında bir Node.js uygulaması.",
    columns: {
      domain: "Alan Adı",
      runtime: "Ortam",
      state: "Durum",
      port: "Port",
      actions: "İşlemler",
    },
    sites: {
      title: "Siteler",
      description:
        "Her alan adının ne çalıştırdığı: kendi dosyaları, bir Node.js uygulaması, bir konteyner ya da bir stack'in servisi.",
      site: "Site",
      runs: "Çalışan",
    },
    runtimes: {
      static: "Statik",
      php: "PHP",
      node: "Node.js",
      container: "Konteyner",
    },
    runtimeHints: {
      static: "Sadece doküman kökündeki dosyalar; .php çalıştırılmaz.",
      php: `Dosyalar ve ${w.projenin} PHP-FPM havuzu üzerinden PHP.`,
      node: "Panelin başlattığı sürekli çalışan bir uygulama; nginx ona yönlendirir (WebSocket dahil).",
      container: `${w.Proje} kullanıcısıyla çalışan rootless bir Podman konteyneri; nginx ona yönlendirir.`,
    },
    stackBadge: (name: string) => `Stack ${name}`,
    stackPaths: (n: number) => `+${n} yol`,
    stackNote: {
      description: "Bir compose stack'i tarafından sunuluyor.",
      lead: (stack: string) => `Bu alan adını ${stack} stack'i sunuyor.`,
      body: (service: string, port: number) =>
        `İstekler ${service}:${port} adresine gider. Yönlendirmeyi Stack'ler bölümünden değiştir; node ve konteyner ayarları geçerli değil.`,
    },
    containersOff:
      "Bu sunucuda konteyner desteği kurulu değil (kurulum betiğini --containers ile yeniden çalıştır).",
    phpOff: `Bu ${w.projede} PHP kapalı, bu yüzden dosyalar statik olarak sunulur.`,
    states: {
      active: "Çalışıyor",
      activating: "Başlıyor",
      deactivating: "Duruyor",
      inactive: "Durdu",
      failed: "Hata",
      reloading: "Yenileniyor",
      installed: "Yapılandırıldı",
      notInstalled: "Kurulu Değil",
    } as Record<string, string>,
    devHint: "Burada systemd yok (geliştirme modu): canlı durum okunamıyor.",
    uptime: (text: string) => `${text} süredir açık`,
    restarts: (n: number) => `${n} yeniden başlatma`,
    actions: {
      configure: "Yapılandır",
      start: "Başlat",
      stop: "Durdur",
      restart: "Yeniden başlat",
      logs: "Günlük",
      more: "İşlemler",
    },
    saved: "Çalışma ortamı kaydedildi",
    controlled: {
      start: "Uygulama başlatıldı",
      stop: "Uygulama durduruldu",
      restart: "Uygulama yeniden başlatıldı",
    },
    peek: {
      title: (domain: string) => `Çalışma Ortamı · ${domain}`,
      runtimeSection: {
        title: "Ortam",
        description: "Değiştirmek domainin web sunucusu ayarını yeniden yazar.",
      },
      runtime: "Ortam",
      appSection: {
        title: "Uygulama",
        description: `${w.Proje} kullanıcısıyla, paketin CPU ve bellek sınırları içinde çalışır. $PORT üzerinde dinlemeli (HOST 127.0.0.1).`,
      },
      command: "Başlatma Komutu",
      commandHint: "Kabuk komutu, örneğin npm start ya da node server.js.",
      workdir: "Çalışma Dizini",
      workdirHint: (home: string) =>
        `${home} içinde göreli yol. "." ${w.proje} dizinidir.`,
      port: "Port",
      portAssigned: "Kaydedince atanır.",
      staticFallback: "Önce Statik Dosyaları Sun",
      staticFallbackHint:
        "Doküman kökündeki mevcut dosyaları nginx sunar; gerisi uygulamaya gider.",
      nodeMemoryLimit: "Bellek Sınırı (MiB)",
      nodeMemoryLimitHint: `İsteğe bağlı, en az 16. Uygulamaya ve her ek sürece, ${w.projenin} sınırına ek olarak uygulanır. Boşsa yalnızca ${w.projenin} sınırı geçerli olur.`,
      nodeMemoryPlaceholder: "Ek sınır yok",
      restartOnDeploy: "Git Dağıtımından Sonra Yeniden Başlat",
      restartOnDeployHint: `Bu ${w.projenin} bir dağıtımı başarılı olunca uygulamayı yeniden başlatır.`,
      envSection: {
        title: "Ortam Değişkenleri",
        description:
          "Sadece uygulama için saklanır, işlem günlüğüne yazılmaz. Gizli değerler geri okunamaz.",
      },
      envKey: "Ad",
      envValue: "Değer",
      secret: "Gizli",
      secretKept: "Kayıtlı · korumak için boş bırak",
      addVar: "Ekle",
      revealValue: "Değeri Göster",
      hideValue: "Değeri Gizle",
      copyValue: "Değeri Kopyala",
      copiedValue: "Kopyalandı",
      noVars: "Henüz değişken yok.",
      removeVar: (key: string) => `${key || "Değişkeni"} kaldır`,
      statusSection: "Durum",
      source: "Kaynak",
      sourceBuild: "Dockerfile'dan Derle",
      sourceImage: "Kayıt Defterinden İmaj",
      sourceSummaryBuild: (context: string, dockerfile: string) =>
        `${context} içinde ${dockerfile}`,
      containerSection: {
        title: "Konteyner",
        description:
          "Kaydetmek imajı derler (ya da çeker) ve konteyneri yeniden başlatır; biraz sürebilir. Uygulama $PORT üzerinde dinlemeli.",
      },
      sourceLabel: "İmaj Kaynağı",
      context: "Derleme Bağlamı",
      contextHint: (home: string) =>
        `Boş: sitenin belge kökü; git deploy canlı sürümü buraya koyar (deploy ya da geri alma imajı yeniden derler). Aksi halde ${home} içinde göreli bir klasör.`,
      dockerfile: "Dockerfile",
      dockerfileHint: "Derleme bağlamına göre yol.",
      image: "İmaj",
      imageHint: "Yalnızca kayıt defteri adresleri (yerel yol ya da tar yok).",
      containerPort: "Konteyner Portu",
      containerPortHint:
        "Uygulamanın konteyner içinde dinlediği port; $PORT olarak verilir.",
      memoryLimit: "Bellek Sınırı (MiB)",
      memoryLimitHint: `İsteğe bağlı. Boşsa yalnızca ${w.projenin} sınırı geçerli olur.`,
      memoryPlaceholder: "Ek sınır yok",
      securitySection: {
        title: "Yetkiler ve Cihazlar",
        description:
          "Konteyner içindeki ek ayrıcalıklar. Eklediklerin konteynerin gerektirdiği seviyeyi belirler.",
      },
      tierNeeded: "Gereken Seviye",
      tierCeiling: `${w.Proje} Seviyesi`,
      capAdd: "Eklenen Yetkiler",
      capAddHint: (standard: string, extended: string) =>
        `Virgülle ayır. Standart: ${standard}. Genişletilmiş şunları ekler: ${extended}. Diğer her şey Güvenilir gerektirir.`,
      devices: "Cihazlar",
      devicesHint:
        "Virgülle ayrılmış HOST[:CONTAINER[:PERMS]]. Genişletilmiş seviye /dev/net/tun ve /dev/fuse cihazlarına kendi yollarında izin verir; diğer cihazlar Güvenilir gerektirir.",
      unmask: "/proc ve /sys Maskesini Kaldır",
      unmaskHint:
        "İç içe Podman ve yeni bir /proc bağlayan sandbox'lar için. Genişletilmiş gerektirir.",
      volumesSection: {
        title: "Kalıcı Klasörler",
        description: `${w.Proje} dizinindeki klasörler konteynere bağlanır; veri yeniden derlemelerde korunur.`,
      },
      volumeName: "Ad",
      volumePath: "Dizin Altındaki Klasör",
      volumeTarget: "Konteynerdeki Yol",
      noVolumes: "Henüz kalıcı klasör yok.",
      addVolume: "Ekle",
      removeVolume: (name: string) => `${name || "Klasörü"} kaldır`,
      restartOnDeployContainerHint: `Bu ${w.projenin} bir git dağıtımı başarılı olunca konteyneri yeniden derler ve başlatır.`,
      state: "Durum",
      pid: "PID",
      memory: "Bellek",
      uptime: "Çalışma Süresi",
      restartsLabel: "Yeniden Başlatma",
      upstream: "Hedef",
      servingSection: {
        title: "Sunum",
        description:
          "nginx'in yolları dosyalara nasıl eşlediği, ek yanıt başlıkları ve tarayıcı önbelleği.",
      },
      urlMode: "URL Modu",
      urlModes: { files: "Dosyalar", clean_urls: "Temiz URL", spa: "SPA" },
      urlModeHints: {
        files: "Yollar dosya ve klasörlere eşlenir; gerisi 404 olur.",
        clean_urls: "/about adresi about.html dosyasını da sunar.",
        spa: "Bilinmeyen yollar /index.html sunar; tek sayfalık uygulamalar için.",
      },
      spaStaticOnly: "SPA yönlendirmesi için ortam Statik olmalı.",
      assetCache: "Dosyaları Tarayıcıda Önbelleğe Al",
      assetCacheHint:
        "Görseller ve fontlar 1 yıl, CSS ve JavaScript 7 gün. Her derlemede değişen dosya adları kullanın.",
      headersSection: {
        title: "Yanıt Başlıkları",
        description:
          "Hatalar ve dosyalar dahil her yanıta eklenir. HSTS ya da Güvenlik ayarındaki aynı başlığın yerine geçer.",
      },
      headerName: "Başlık",
      headerValue: "Değer",
      headerPick: "Başlık Seçin",
      addHeader: "Başlık Ekle",
      noHeaders: "Ek başlık yok.",
      removeHeader: (name: string) => `${name || "Başlığı"} kaldır`,
    },
    processes: {
      title: "Süreçler",
      description:
        "Uygulamanın yanında çalışan ek süreçler: onun değişkenlerini paylaşır, aynı kullanıcıyla ve sadece uygulama çalışırken çalışırlar.",
      add: "Süreç Ekle",
      count: (n: number) => `+${n} süreç`,
      empty: "Ek süreç yok",
      emptyHint:
        "Web uygulamasının yanında çalışan bir worker ya da /api/ gibi bir yoldan erişilen ikinci bir sunucu (örneğin bir API) ekle.",
      columns: {
        process: "Süreç",
        routes: "Port ve Yollar",
        state: "Durum",
      },
      noPort: "Port Yok",
      strip: "Önek Atılır",
      stripTitle: "İstek sürece ulaşmadan önce önek kaldırılır.",
      exactTitle: "Tam yol: yalnızca bu yol, altındakiler değil.",
      wanted: { running: "Çalışmalı", stopped: "Elle Durduruldu" },
      appStopped: "Uygulamayla Başlar",
      menu: (name: string) => `${name} işlemleri`,
      edit: "Düzenle",
      remove: "Kaldır",
      saved: (name: string) => `${name} süreci kaydedildi`,
      removed: (name: string) => `${name} süreci kaldırıldı`,
      controlled: {
        start: (name: string) => `${name} süreci başlatıldı`,
        stop: (name: string) => `${name} süreci durduruldu`,
        restart: (name: string) => `${name} süreci yeniden başlatıldı`,
      },
      dialog: {
        addTitle: "Süreç Ekle",
        editTitle: (name: string) => `${name} sürecini düzenle`,
        description: `${w.Proje} kullanıcısıyla, uygulamanın değişkenleriyle çalışır; uygulamayla birlikte başlar ve durur.`,
        name: "Ad",
        nameHint:
          "Küçük harf, rakam ve tire; harfle başlamalı. Sonradan değiştirilemez.",
        command: "Komut",
        commandHint: "Kabuk komutu, örneğin node worker.js ya da npm run api.",
        workdir: "Çalışma Dizini",
        workdirHint: (dir: string) =>
          `Boş bırakılırsa uygulamanın dizini (${dir}) kullanılır.`,
        ownPort: "Kendi Portu",
        ownPortHint:
          "Panel bir port atar ve $PORT'u ayarlar. Yollar için gerekli.",
        routes: "Yollar",
        routesHint:
          "Bu yolların altındaki istekler uygulama yerine bu sürece gider: /api/ veya /api (/api/... da, /apiary değil). Tam, yalnızca o yolu eşler, ör. /health.",
        routesNeedPort: "Bu sürece yol yönlendirmek için Kendi portu'nu aç.",
        routePath: "Yol",
        stripPrefix: "Öneki At",
        exact: "Tam",
        exactHint: "Yalnızca bu yol; önek atılamaz.",
        addRoute: "Yol Ekle",
        removeRoute: (path: string) => `${path || "Yolu"} kaldır`,
        env: "Ortam Değişkenleri",
        envHint:
          "Uygulamanın değişkenlerine eklenir; aynı ad uygulamadaki değeri ezer.",
        save: "Kaydet",
        create: "Süreç Ekle",
      },
      removeDialog: {
        title: (name: string) => `${name} süreci kaldırılsın mı?`,
        description:
          "Süreç durdurulur ve servisi silinir. Uygulama çalışmaya devam eder.",
        consequences: (unit: string) => [
          `${unit} servisi durdurulup silinir.`,
          "Sürecin kendi değişkenleri ve yolları silinir.",
        ],
        confirm: (name: string) => `Onaylamak için ${name} yaz`,
        submit: "Süreci Kaldır",
      },
    },
    logs: {
      title: (domain: string) => `Günlük · ${domain}`,
      processTitle: (name: string, domain: string) =>
        `Günlük · ${name} · ${domain}`,
      processDescription: "Sürecin günlüğünün son satırları.",
      description: "Uygulama günlüğünün son satırları.",
      refresh: "Yenile",
      empty: "Henüz günlük satırı yok.",
      emptyHint:
        "Günlük sunucudaki systemd günlüğünden okunur (geliştirme modunda boştur).",
    },
  },
}))
