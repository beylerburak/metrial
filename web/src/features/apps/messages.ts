import { defineMessages } from "@/i18n"

export const appsMessages = defineMessages({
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
    runtimes: {
      static: "Static",
      php: "PHP",
      node: "Node.js",
      container: "Container",
    },
    runtimeHints: {
      static: "Files from the document root only; .php is not executed.",
      php: "Files plus PHP through the subscription's PHP-FPM pool.",
      node: "A long-running app started by the panel; nginx proxies to it (WebSockets included).",
      container:
        "A rootless Podman container run as the subscription's user; nginx proxies to it.",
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
    phpOff: "PHP is off for this subscription, so files are served as static.",
    states: {
      active: "Running",
      activating: "Starting",
      deactivating: "Stopping",
      inactive: "Stopped",
      failed: "Failed",
      reloading: "Reloading",
      installed: "Configured",
      notInstalled: "Not installed",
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
        description:
          "Runs as the subscription's user, inside the plan's CPU and memory limits. Listen on $PORT (HOST is 127.0.0.1).",
      },
      command: "Start command",
      commandHint: "Shell command, e.g. npm start or node server.js.",
      workdir: "Working directory",
      workdirHint: (home: string) =>
        `Relative to ${home}. "." is the subscription home.`,
      port: "Port",
      portAssigned: "Assigned when saved.",
      staticFallback: "Serve static files first",
      staticFallbackHint:
        "Existing files in the document root are served by nginx; everything else goes to the app.",
      nodeMemoryLimit: "Memory limit (MiB)",
      nodeMemoryLimitHint:
        "Optional, 16 or more. Applies to the app and to each extra process on top of the subscription's limit. Empty means only the subscription's limit applies.",
      nodeMemoryPlaceholder: "No extra limit",
      restartOnDeploy: "Restart after git deploy",
      restartOnDeployHint:
        "Restarts the app when a deployment of this subscription succeeds.",
      envSection: {
        title: "Environment variables",
        description:
          "Stored for the app only, never in the action log. Secret values cannot be read back.",
      },
      envKey: "Name",
      envValue: "Value",
      secret: "Secret",
      secretKept: "Saved · leave empty to keep",
      addVar: "Add",
      revealValue: "Show value",
      hideValue: "Hide value",
      copyValue: "Copy value",
      copiedValue: "Copied",
      noVars: "No variables yet.",
      removeVar: (key: string) => `Remove ${key || "variable"}`,
      statusSection: "Status",
      source: "Source",
      sourceBuild: "Build from Dockerfile",
      sourceImage: "Registry image",
      sourceSummaryBuild: (context: string, dockerfile: string) =>
        `Dockerfile ${dockerfile} in ${context}`,
      containerSection: {
        title: "Container",
        description:
          "Saving builds the image (or pulls it) and restarts the container; this can take a while. The app must listen on $PORT.",
      },
      sourceLabel: "Image source",
      context: "Build context",
      contextHint: (home: string) =>
        `Empty: the site's document root, where its git deploy puts the live release (a deploy or rollback rebuilds the image). Otherwise a folder relative to ${home}.`,
      dockerfile: "Dockerfile",
      dockerfileHint: "Path relative to the build context.",
      image: "Image",
      imageHint: "Registry references only (no local paths or tarballs).",
      containerPort: "Container port",
      containerPortHint:
        "The port the app listens on inside the container; it is passed as $PORT.",
      memoryLimit: "Memory limit (MiB)",
      memoryLimitHint:
        "Optional. Empty means only the subscription's limit applies.",
      memoryPlaceholder: "No extra limit",
      securitySection: {
        title: "Capabilities and devices",
        description:
          "Extra privileges inside the container. What you add decides the container tier it needs.",
      },
      tierNeeded: "Needed tier",
      tierCeiling: "Subscription tier",
      capAdd: "Added capabilities",
      capAddHint: (standard: string, extended: string) =>
        `Comma-separated. Standard: ${standard}. Extended adds ${extended}. Anything else needs Trusted.`,
      devices: "Devices",
      devicesHint:
        "Comma-separated HOST[:CONTAINER[:PERMS]]. Extended allows /dev/net/tun and /dev/fuse at their own path; other devices need Trusted.",
      unmask: "Unmask /proc and /sys",
      unmaskHint:
        "For nested Podman and sandboxes that mount a fresh /proc. Needs Extended.",
      volumesSection: {
        title: "Persistent folders",
        description:
          "Folders in the subscription home mounted into the container, so data survives rebuilds.",
      },
      volumeName: "Name",
      volumePath: "Folder under home",
      volumeTarget: "Path in container",
      noVolumes: "No persistent folders yet.",
      addVolume: "Add",
      removeVolume: (name: string) => `Remove ${name || "folder"}`,
      restartOnDeployContainerHint:
        "Rebuilds and restarts the container after a git deployment of this subscription succeeds.",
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
      urlMode: "URL mode",
      urlModes: { files: "Files", clean_urls: "Clean URLs", spa: "SPA" },
      urlModeHints: {
        files: "Paths map to files and folders; anything else is a 404.",
        clean_urls: "/about also serves about.html.",
        spa: "Unknown paths serve /index.html, for single-page apps.",
      },
      spaStaticOnly: "SPA fallback needs the Static runtime.",
      assetCache: "Cache assets in browsers",
      assetCacheHint:
        "Images and fonts for 1 year, CSS and JavaScript for 7 days. Use file names that change with each build.",
      headersSection: {
        title: "Response headers",
        description:
          "Added to every response, errors and assets included. Replaces the same header from HSTS or Security.",
      },
      headerName: "Header",
      headerValue: "Value",
      headerPick: "Choose a header",
      addHeader: "Add header",
      noHeaders: "No extra headers.",
      removeHeader: (name: string) => `Remove ${name || "header"}`,
    },
    processes: {
      title: "Processes",
      description:
        "Extra processes next to the app: they share its variables, run as the same user, and run only while the app runs.",
      add: "Add process",
      count: (n: number) => (n === 1 ? "+1 process" : `+${n} processes`),
      empty: "No extra processes",
      emptyHint:
        "Add a worker that runs next to the web app, or a second server (e.g. an API) reached through a path such as /api/.",
      columns: {
        process: "Process",
        routes: "Port & routes",
        state: "State",
      },
      noPort: "No port",
      strip: "strip",
      stripTitle:
        "The prefix is removed before the request reaches the process.",
      exactTitle: "Exact path: only this path, not the ones under it.",
      wanted: { running: "Should run", stopped: "Stopped manually" },
      appStopped: "Starts with the app",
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
        addTitle: "Add process",
        editTitle: (name: string) => `Edit process ${name}`,
        description:
          "Runs as the subscription's user with the app's variables, and starts and stops with the app.",
        name: "Name",
        nameHint:
          "Lowercase letters, digits and dashes, starting with a letter. Cannot be changed later.",
        command: "Command",
        commandHint: "Shell command, e.g. node worker.js or npm run api.",
        workdir: "Working directory",
        workdirHint: (dir: string) =>
          `Empty uses the app's directory (${dir}).`,
        ownPort: "Own port",
        ownPortHint:
          "The panel assigns a port and sets $PORT. Needed for routes.",
        routes: "Routes",
        routesHint:
          "Requests under these paths go to this process instead of the app: /api/ or /api (also /api/..., not /apiary). Exact matches only that path, e.g. /health.",
        routesNeedPort: "Turn on Own port to route paths to this process.",
        routePath: "Path",
        stripPrefix: "Strip prefix",
        exact: "Exact",
        exactHint: "Exact path only; no strip prefix.",
        addRoute: "Add route",
        removeRoute: (path: string) => `Remove route ${path}`,
        env: "Environment variables",
        envHint:
          "Added to the app's variables; the same name overrides the app's value.",
        save: "Save",
        create: "Add process",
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
        submit: "Remove process",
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
    title: "Çalışma ortamı",
    empty: "Henüz domain yok.",
    description:
      "Her alan adının ne çalıştırdığı: statik dosyalar, PHP ya da nginx arkasında bir Node.js uygulaması.",
    columns: {
      domain: "Alan adı",
      runtime: "Ortam",
      state: "Durum",
      port: "Port",
      actions: "İşlemler",
    },
    runtimes: {
      static: "Statik",
      php: "PHP",
      node: "Node.js",
      container: "Konteyner",
    },
    runtimeHints: {
      static: "Sadece doküman kökündeki dosyalar; .php çalıştırılmaz.",
      php: "Dosyalar ve aboneliğin PHP-FPM havuzu üzerinden PHP.",
      node: "Panelin başlattığı sürekli çalışan bir uygulama; nginx ona yönlendirir (WebSocket dahil).",
      container:
        "Abonelik kullanıcısıyla çalışan rootless bir Podman konteyneri; nginx ona yönlendirir.",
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
    phpOff:
      "Bu abonelikte PHP kapalı, bu yüzden dosyalar statik olarak sunulur.",
    states: {
      active: "Çalışıyor",
      activating: "Başlıyor",
      deactivating: "Duruyor",
      inactive: "Durdu",
      failed: "Hata",
      reloading: "Yenileniyor",
      installed: "Yapılandırıldı",
      notInstalled: "Kurulu değil",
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
      title: (domain: string) => `Çalışma ortamı · ${domain}`,
      runtimeSection: {
        title: "Ortam",
        description: "Değiştirmek domainin web sunucusu ayarını yeniden yazar.",
      },
      runtime: "Ortam",
      appSection: {
        title: "Uygulama",
        description:
          "Abonelik kullanıcısıyla, paketin CPU ve bellek sınırları içinde çalışır. $PORT üzerinde dinlemeli (HOST 127.0.0.1).",
      },
      command: "Başlatma komutu",
      commandHint: "Kabuk komutu, örneğin npm start ya da node server.js.",
      workdir: "Çalışma dizini",
      workdirHint: (home: string) =>
        `${home} içinde göreli yol. "." abonelik dizinidir.`,
      port: "Port",
      portAssigned: "Kaydedince atanır.",
      staticFallback: "Önce statik dosyaları sun",
      staticFallbackHint:
        "Doküman kökündeki mevcut dosyaları nginx sunar; gerisi uygulamaya gider.",
      nodeMemoryLimit: "Bellek sınırı (MiB)",
      nodeMemoryLimitHint:
        "İsteğe bağlı, en az 16. Uygulamaya ve her ek sürece, aboneliğin sınırına ek olarak uygulanır. Boşsa yalnızca aboneliğin sınırı geçerli olur.",
      nodeMemoryPlaceholder: "Ek sınır yok",
      restartOnDeploy: "Git dağıtımından sonra yeniden başlat",
      restartOnDeployHint:
        "Bu aboneliğin bir dağıtımı başarılı olunca uygulamayı yeniden başlatır.",
      envSection: {
        title: "Ortam değişkenleri",
        description:
          "Sadece uygulama için saklanır, işlem günlüğüne yazılmaz. Gizli değerler geri okunamaz.",
      },
      envKey: "Ad",
      envValue: "Değer",
      secret: "Gizli",
      secretKept: "Kayıtlı · korumak için boş bırak",
      addVar: "Ekle",
      revealValue: "Değeri göster",
      hideValue: "Değeri gizle",
      copyValue: "Değeri kopyala",
      copiedValue: "Kopyalandı",
      noVars: "Henüz değişken yok.",
      removeVar: (key: string) => `${key || "Değişkeni"} kaldır`,
      statusSection: "Durum",
      source: "Kaynak",
      sourceBuild: "Dockerfile'dan derle",
      sourceImage: "Kayıt defterinden imaj",
      sourceSummaryBuild: (context: string, dockerfile: string) =>
        `${context} içinde ${dockerfile}`,
      containerSection: {
        title: "Konteyner",
        description:
          "Kaydetmek imajı derler (ya da çeker) ve konteyneri yeniden başlatır; biraz sürebilir. Uygulama $PORT üzerinde dinlemeli.",
      },
      sourceLabel: "İmaj kaynağı",
      context: "Derleme bağlamı",
      contextHint: (home: string) =>
        `Boş: sitenin belge kökü; git deploy canlı sürümü buraya koyar (deploy ya da geri alma imajı yeniden derler). Aksi halde ${home} içinde göreli bir klasör.`,
      dockerfile: "Dockerfile",
      dockerfileHint: "Derleme bağlamına göre yol.",
      image: "İmaj",
      imageHint: "Yalnızca kayıt defteri adresleri (yerel yol ya da tar yok).",
      containerPort: "Konteyner portu",
      containerPortHint:
        "Uygulamanın konteyner içinde dinlediği port; $PORT olarak verilir.",
      memoryLimit: "Bellek sınırı (MiB)",
      memoryLimitHint:
        "İsteğe bağlı. Boşsa yalnızca aboneliğin sınırı geçerli olur.",
      memoryPlaceholder: "Ek sınır yok",
      securitySection: {
        title: "Yetkiler ve cihazlar",
        description:
          "Konteyner içindeki ek ayrıcalıklar. Eklediklerin konteynerin gerektirdiği seviyeyi belirler.",
      },
      tierNeeded: "Gereken seviye",
      tierCeiling: "Abonelik seviyesi",
      capAdd: "Eklenen yetkiler",
      capAddHint: (standard: string, extended: string) =>
        `Virgülle ayır. Standart: ${standard}. Genişletilmiş şunları ekler: ${extended}. Diğer her şey Güvenilir gerektirir.`,
      devices: "Cihazlar",
      devicesHint:
        "Virgülle ayrılmış HOST[:CONTAINER[:PERMS]]. Genişletilmiş seviye /dev/net/tun ve /dev/fuse cihazlarına kendi yollarında izin verir; diğer cihazlar Güvenilir gerektirir.",
      unmask: "/proc ve /sys maskesini kaldır",
      unmaskHint:
        "İç içe Podman ve yeni bir /proc bağlayan sandbox'lar için. Genişletilmiş gerektirir.",
      volumesSection: {
        title: "Kalıcı klasörler",
        description:
          "Abonelik dizinindeki klasörler konteynere bağlanır; veri yeniden derlemelerde korunur.",
      },
      volumeName: "Ad",
      volumePath: "Dizin altındaki klasör",
      volumeTarget: "Konteynerdeki yol",
      noVolumes: "Henüz kalıcı klasör yok.",
      addVolume: "Ekle",
      removeVolume: (name: string) => `${name || "Klasörü"} kaldır`,
      restartOnDeployContainerHint:
        "Bu aboneliğin bir git dağıtımı başarılı olunca konteyneri yeniden derler ve başlatır.",
      state: "Durum",
      pid: "PID",
      memory: "Bellek",
      uptime: "Çalışma süresi",
      restartsLabel: "Yeniden başlatma",
      upstream: "Hedef",
      servingSection: {
        title: "Sunum",
        description:
          "nginx'in yolları dosyalara nasıl eşlediği, ek yanıt başlıkları ve tarayıcı önbelleği.",
      },
      urlMode: "URL modu",
      urlModes: { files: "Dosyalar", clean_urls: "Temiz URL", spa: "SPA" },
      urlModeHints: {
        files: "Yollar dosya ve klasörlere eşlenir; gerisi 404 olur.",
        clean_urls: "/about adresi about.html dosyasını da sunar.",
        spa: "Bilinmeyen yollar /index.html sunar; tek sayfalık uygulamalar için.",
      },
      spaStaticOnly: "SPA yönlendirmesi için ortam Statik olmalı.",
      assetCache: "Dosyaları tarayıcıda önbelleğe al",
      assetCacheHint:
        "Görseller ve fontlar 1 yıl, CSS ve JavaScript 7 gün. Her derlemede değişen dosya adları kullanın.",
      headersSection: {
        title: "Yanıt başlıkları",
        description:
          "Hatalar ve dosyalar dahil her yanıta eklenir. HSTS ya da Güvenlik ayarındaki aynı başlığın yerine geçer.",
      },
      headerName: "Başlık",
      headerValue: "Değer",
      headerPick: "Başlık seçin",
      addHeader: "Başlık ekle",
      noHeaders: "Ek başlık yok.",
      removeHeader: (name: string) => `${name || "Başlığı"} kaldır`,
    },
    processes: {
      title: "Süreçler",
      description:
        "Uygulamanın yanında çalışan ek süreçler: onun değişkenlerini paylaşır, aynı kullanıcıyla ve sadece uygulama çalışırken çalışırlar.",
      add: "Süreç ekle",
      count: (n: number) => `+${n} süreç`,
      empty: "Ek süreç yok",
      emptyHint:
        "Web uygulamasının yanında çalışan bir worker ya da /api/ gibi bir yoldan erişilen ikinci bir sunucu (örneğin bir API) ekle.",
      columns: {
        process: "Süreç",
        routes: "Port ve yollar",
        state: "Durum",
      },
      noPort: "Port yok",
      strip: "önek atılır",
      stripTitle: "İstek sürece ulaşmadan önce önek kaldırılır.",
      exactTitle: "Tam yol: yalnızca bu yol, altındakiler değil.",
      wanted: { running: "Çalışmalı", stopped: "Elle durduruldu" },
      appStopped: "Uygulamayla başlar",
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
        addTitle: "Süreç ekle",
        editTitle: (name: string) => `${name} sürecini düzenle`,
        description:
          "Abonelik kullanıcısıyla, uygulamanın değişkenleriyle çalışır; uygulamayla birlikte başlar ve durur.",
        name: "Ad",
        nameHint:
          "Küçük harf, rakam ve tire; harfle başlamalı. Sonradan değiştirilemez.",
        command: "Komut",
        commandHint: "Kabuk komutu, örneğin node worker.js ya da npm run api.",
        workdir: "Çalışma dizini",
        workdirHint: (dir: string) =>
          `Boş bırakılırsa uygulamanın dizini (${dir}) kullanılır.`,
        ownPort: "Kendi portu",
        ownPortHint:
          "Panel bir port atar ve $PORT'u ayarlar. Yollar için gerekli.",
        routes: "Yollar",
        routesHint:
          "Bu yolların altındaki istekler uygulama yerine bu sürece gider: /api/ veya /api (/api/... da, /apiary değil). Tam, yalnızca o yolu eşler, ör. /health.",
        routesNeedPort: "Bu sürece yol yönlendirmek için Kendi portu'nu aç.",
        routePath: "Yol",
        stripPrefix: "Öneki at",
        exact: "Tam",
        exactHint: "Yalnızca bu yol; önek atılamaz.",
        addRoute: "Yol ekle",
        removeRoute: (path: string) => `${path || "Yolu"} kaldır`,
        env: "Ortam değişkenleri",
        envHint:
          "Uygulamanın değişkenlerine eklenir; aynı ad uygulamadaki değeri ezer.",
        save: "Kaydet",
        create: "Süreç ekle",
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
        submit: "Süreci kaldır",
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
})
