import { defineMessages } from "@/i18n"

export const gitDeployMessages = defineMessages({
  en: {
    title: "Git deploy",
    tab: "Git deploy",
    description:
      "Deploy this site from a Git repository. Every deployment is built into a new release that goes live when it succeeds.",
    notConnected: "Not connected",
    connect: "Connect repository",
    saved: "Repository saved",
    disconnected: "Repository disconnected",
    deployStarted: "Deployment started",
    deploySucceeded: "Deployment succeeded",
    deployFailed: "Deployment failed",
    deployConflict:
      "A deployment is already running, or the subscription is suspended.",
    repository: "Repository",
    branch: "Branch",
    subdir: "Subdirectory",
    subdirRoot: "Repository root",
    autoDeploy: "Deploy on push",
    autoDeployOn: "A push to the branch deploys this site.",
    autoDeployOff: "Only manual deployments.",
    watchPaths: "Also watch",
    workspaceDeps: "Workspace dependencies",
    workspaceDepsNone: "None",
    workspaceDepsNotPackage:
      "Not a workspace package: watch paths decide",
    lastPush: "Last push",
    pushDeployed: "Deployed",
    pushSkipped: "Skipped",
    keepReleases: "Releases kept",
    releases: (n: number) => (n === 1 ? "1 release" : `${n} releases`),
    sharedWith: (domains: string[]) =>
      `Also used by ${domains.join(", ")}. They share this deploy key and webhook.`,
    deployKey: "Deploy key",
    deployKeyHint:
      "Add this as a read-only deploy key in GitHub/GitLab. Not needed for public https repositories.",
    deployKeyMissing: "The key is not available yet.",
    webhook: "Webhook URL",
    webhookHint:
      "Send push events here to deploy automatically. One webhook serves every site of the subscription that uses this repository.",
    copy: "Copy",
    copied: "Copied",
    deploy: "Deploy now",
    moreActions: "More actions",
    edit: "Edit",
    disconnect: "Disconnect",
    dialog: {
      connectTitle: "Connect repository",
      editTitle: "Edit repository",
      description:
        "The branch is cloned next to the site and every deployment is published into its document root.",
      url: "Repository URL",
      urlPlaceholder: "https://github.com/acme/site.git",
      urlHint: "https://, ssh:// or git@host:path.",
      branch: "Branch",
      subdir: "Subdirectory",
      subdirPlaceholder: "apps/web",
      subdirHint:
        "For a monorepo: the folder of this site. Leave empty for the repository root.",
      advanced: "Advanced",
      watchPaths: "Extra watched paths",
      watchPathsPlaceholder: "packages/ui\npackages/config",
      watchPathsHint:
        "One path per line. A push that changes them also deploys this site (shared packages).",
      sharedPaths: "Shared paths",
      sharedPathsPlaceholder: "uploads\ndata/app.sqlite",
      sharedPathsHint:
        "Enter up to 20 relative file or folder paths, separated by commas or new lines. Their contents persist across deployments.",
      keepReleases: "Releases kept",
      keepReleasesHint:
        "How many earlier releases stay on disk for a rollback (1 to 50).",
      autoDeploy: "Deploy on push",
      autoDeployHint:
        "Deploy when the webhook reports a push that touches this site.",
      invalid:
        "Enter an https:// or SSH repository address, a valid branch and valid relative paths.",
      connectSubmit: "Connect",
      editSubmit: "Save",
      footnote:
        "Connecting creates a deploy key and a webhook URL (shared by the sites of this subscription that use the same repository). Add them to your Git host to deploy on every push; nothing is published until a deployment runs.",
    },
    disconnectDialog: {
      title: "Disconnect repository",
      description:
        "The files already published stay as they are, but this site is no longer deployed from Git.",
      consequences: [
        "The working copy is deleted.",
        "All kept releases are deleted, so there is nothing to roll back to.",
      ],
      confirm: (domain: string) => `Type ${domain} to confirm`,
      submit: "Disconnect",
    },
    deployments: {
      queueNote: (reason: string, position: number) =>
        `${reason} · position ${position}`,
      title: "Deployments",
      description: "The 30 most recent deployments.",
      empty: "No deployments yet.",
      search: "Search deployments",
      emptyState: {
        title: "No deployments yet",
        description:
          "Deployments appear here after the first fetch, manual or from the webhook.",
      },
      status: {
        queued: "Queued",
        running: "Running",
        succeeded: "Succeeded",
        failed: "Failed",
      },
      trigger: { manual: "Manual", webhook: "Webhook" },
      kind: { deploy: "Deploy", rollback: "Rollback" },
      live: "Live",
      columns: {
        site: "Site",
        status: "Status",
        kind: "Kind",
        commit: "Commit",
        trigger: "Trigger",
        started: "Started",
        duration: "Duration",
      },
      noCommit: "No commit information",
      rollbackOf: (id: number) => `Rollback to #${id}`,
      open: (id: number) => `Open the log of deployment #${id}`,
      log: "Show log",
      actionsFor: (id: number) => `Actions for deployment #${id}`,
    },
    rollback: {
      action: "Roll back to this release",
      title: "Roll back",
      description: (id: number) =>
        `Deployment #${id}'s release becomes the live one again. Nothing is rebuilt.`,
      submit: "Roll back",
      started: "Rollback started",
    },
    overview: {
      sites: "Sites",
      sitesDescription:
        "Sites of this subscription that deploy from a Git repository. Connect one from a domain's menu.",
      columns: {
        site: "Site",
        repository: "Repository",
        branch: "Branch",
        subdir: "Subdirectory",
        last: "Last deployment",
      },
      noDeployment: "Never deployed",
      settings: "Git settings",
      deployFor: (domain: string) => `Deploy ${domain}`,
      emptyTitle: "No site deploys from Git yet",
      emptyDescription:
        "Open a domain on the Domains tab and connect a repository to it. Several sites can use the same repository, each with its own subdirectory.",
      openDomains: "Open domains",
      deploymentsDescription: "The latest deployments across all sites.",
    },
    sharedEnv: {
      title: "Shared environment",
      description:
        "Variables every site of this subscription gets, in the build and in node apps. A variable a site sets itself wins.",
      saved: "Shared variables saved",
      savedRestarted: (apps: string[]) =>
        `Shared variables saved. Restarted: ${apps.join(", ")}.`,
      hint: "Secret values are never shown again and are masked in deployment logs. Saving restarts the node apps so they pick the change up.",
      submit: "Save variables",
    },
    log: {
      title: (id: number) => `Deployment #${id}`,
      empty: "No output yet.",
      loading: "Loading log…",
      commit: "Commit",
      started: "Started",
      duration: "Duration",
      triggeredBy: "Triggered by",
    },
    build: {
      label: "Build",
      none: "No build step: the repository is published as it is.",
      publishes: (dir: string) =>
        dir === "." ? "Publishes the whole repository" : `Publishes ${dir}/`,
      runsIn: (dir: string) =>
        dir === "." ? "Runs in the repository folder" : `Runs in ${dir}/`,
      variables: (n: number) => (n === 1 ? "1 variable" : `${n} variables`),
      configure: "Configure",
      saved: "Build settings saved",
      title: "Build settings",
      description:
        "The command runs as the site user in a new release after each fetch. The live site only changes when it succeeds.",
      command: "Build command",
      commandPlaceholder: "npm ci && npm run build",
      commandHint:
        "Leave empty to publish the repository without building. Put secrets in variables, not here.",
      publishDir: "Publish directory",
      publishDirPlaceholder: "dist",
      publishDirHint:
        "Folder of the site's directory copied into the document root, e.g. dist, public or . for everything.",
      workingDir: "Working directory",
      workingDirHint:
        "Folder of the site's directory the node app runs in, e.g. . or dist.",
      detect: "Detect",
      detecting: "Reading the repository…",
      detected: (label: string) => `Detected: ${label}`,
      apply: "Use suggestion",
      noBuild: "no build",
      staticFiles: "Static files",
      variablesTitle: "Build variables",
      variablesHint:
        "Given to the build command, on top of the shared environment of the subscription; a variable here wins. Secret values are never shown again and are masked in deployment logs.",
      addVariable: "Add variable",
      key: "Name",
      value: "Value",
      secret: "Secret",
      type: "Type",
      plain: "Plain",
      secretKept: "Unchanged secret",
      remove: (key: string) => `Remove ${key || "variable"}`,
      submit: "Save",
      notes: {
        next_server:
          "Only a static export (output: 'export' in next.config) can be published as files; a Next.js server needs the node runtime.",
        nuxt_server:
          "Static hosting needs nuxt generate; a Nuxt server needs the node runtime.",
        sveltekit_adapter:
          "Files can only be published with @sveltejs/adapter-static.",
        node_publish_dir:
          "Check the publish directory: it is where the build script writes its output.",
        missing_build_script: 'package.json has no "build" script yet.',
        missing_generate_script: 'package.json has no "generate" script yet.',
        docroot_public: "Point the domain's document root at httpdocs/public.",
        needs_composer: "Needs composer on the server.",
        needs_hugo: "Needs hugo on the server.",
      } as Record<string, string>,
    },
  },
  tr: {
    title: "Git ile dağıtım",
    tab: "Git dağıtımı",
    description:
      "Bu siteyi bir Git deposundan dağıt. Her dağıtım yeni bir sürüme derlenir ve başarılı olunca canlıya geçer.",
    notConnected: "Bağlı değil",
    connect: "Depo bağla",
    saved: "Depo kaydedildi",
    disconnected: "Depo bağlantısı kaldırıldı",
    deployStarted: "Dağıtım başlatıldı",
    deploySucceeded: "Dağıtım tamamlandı",
    deployFailed: "Dağıtım başarısız oldu",
    deployConflict: "Bir dağıtım zaten çalışıyor ya da abonelik askıda.",
    repository: "Depo",
    branch: "Dal",
    subdir: "Alt klasör",
    subdirRoot: "Depo kökü",
    autoDeploy: "Push'ta dağıt",
    autoDeployOn: "Dala yapılan bir push bu siteyi dağıtır.",
    autoDeployOff: "Yalnızca elle dağıtım.",
    watchPaths: "Ek izlenen yollar",
    workspaceDeps: "Çalışma alanı bağımlılıkları",
    workspaceDepsNone: "Yok",
    workspaceDepsNotPackage:
      "Çalışma alanı paketi değil: izlenen yollar belirler",
    lastPush: "Son push",
    pushDeployed: "Dağıtıldı",
    pushSkipped: "Atlandı",
    keepReleases: "Tutulan sürüm",
    releases: (n: number) => `${n} sürüm`,
    sharedWith: (domains: string[]) =>
      `${domains.join(", ")} da bu depoyu kullanıyor. Aynı dağıtım anahtarı ve webhook'u paylaşırlar.`,
    deployKey: "Dağıtım anahtarı",
    deployKeyHint:
      "Bunu GitHub/GitLab'da salt okunur deploy key olarak ekle. Herkese açık https depoları için gerekmez.",
    deployKeyMissing: "Anahtar henüz hazır değil.",
    webhook: "Webhook adresi",
    webhookHint:
      "Otomatik dağıtım için push olaylarını buraya gönder. Aboneliğin bu depoyu kullanan tüm siteleri tek webhook'u paylaşır.",
    copy: "Kopyala",
    copied: "Kopyalandı",
    deploy: "Şimdi dağıt",
    moreActions: "Diğer işlemler",
    edit: "Düzenle",
    disconnect: "Bağlantıyı kaldır",
    dialog: {
      connectTitle: "Depo bağla",
      editTitle: "Depoyu düzenle",
      description:
        "Dal sitenin yanına klonlanır ve her dağıtım belge kök dizinine yayınlanır.",
      url: "Depo adresi",
      urlPlaceholder: "https://github.com/firma/site.git",
      urlHint: "https://, ssh:// veya git@host:yol.",
      branch: "Dal",
      subdir: "Alt klasör",
      subdirPlaceholder: "apps/web",
      subdirHint:
        "Monorepo için: bu sitenin klasörü. Depo kökü için boş bırak.",
      advanced: "Gelişmiş",
      watchPaths: "Ek izlenen yollar",
      watchPathsPlaceholder: "packages/ui\npackages/config",
      watchPathsHint:
        "Satır başına bir yol. Bunları değiştiren bir push bu siteyi de dağıtır (ortak paketler).",
      sharedPaths: "Paylaşılan yollar",
      sharedPathsPlaceholder: "uploads\ndata/app.sqlite",
      sharedPathsHint:
        "En fazla 20 göreli dosya veya klasör yolunu virgülle ayırarak ya da ayrı satırlara yaz. İçerikleri dağıtımlar arasında korunur.",
      keepReleases: "Tutulan sürüm sayısı",
      keepReleasesHint:
        "Geri alma için diskte kaç eski sürüm kalsın (1 ile 50 arası).",
      autoDeploy: "Push'ta dağıt",
      autoDeployHint: "Webhook bu siteyi etkileyen bir push bildirince dağıt.",
      invalid:
        "Geçerli bir https:// ya da SSH depo adresi, dal adı ve göreli yollar gir.",
      connectSubmit: "Bağla",
      editSubmit: "Kaydet",
      footnote:
        "Bağlayınca bir dağıtım anahtarı ve webhook adresi oluşur (aynı depoyu kullanan abonelik siteleri paylaşır). Git sağlayıcına ekleyerek her push'ta dağıtım yapabilirsin; bir dağıtım çalışana kadar hiçbir şey yayınlanmaz.",
    },
    disconnectDialog: {
      title: "Depo bağlantısını kaldır",
      description:
        "Yayınlanmış dosyalar olduğu gibi kalır ama bu site artık Git'ten dağıtılmaz.",
      consequences: [
        "Çalışma kopyası silinir.",
        "Tutulan tüm sürümler silinir, geri alınacak bir şey kalmaz.",
      ],
      confirm: (domain: string) => `Onaylamak için ${domain} yaz`,
      submit: "Bağlantıyı kaldır",
    },
    deployments: {
      queueNote: (reason: string, position: number) =>
        `${reason} · sıra ${position}`,
      title: "Dağıtımlar",
      description: "En son 30 dağıtım.",
      empty: "Henüz dağıtım yok.",
      search: "Dağıtım ara",
      emptyState: {
        title: "Henüz dağıtım yok",
        description:
          "Dağıtımlar ilk çekmeden sonra, elle ya da webhook ile burada görünür.",
      },
      status: {
        queued: "Sırada",
        running: "Çalışıyor",
        succeeded: "Başarılı",
        failed: "Başarısız",
      },
      trigger: { manual: "Elle", webhook: "Webhook" },
      kind: { deploy: "Dağıtım", rollback: "Geri alma" },
      live: "Canlı",
      columns: {
        site: "Site",
        status: "Durum",
        kind: "Tür",
        commit: "Commit",
        trigger: "Tetikleyen",
        started: "Başlangıç",
        duration: "Süre",
      },
      noCommit: "Commit bilgisi yok",
      rollbackOf: (id: number) => `#${id} sürümüne geri alma`,
      open: (id: number) => `#${id} numaralı dağıtımın günlüğünü aç`,
      log: "Günlüğü göster",
      actionsFor: (id: number) => `#${id} dağıtımı için işlemler`,
    },
    rollback: {
      action: "Bu sürüme geri al",
      title: "Geri al",
      description: (id: number) =>
        `#${id} numaralı dağıtımın sürümü yeniden canlıya geçer. Yeniden derleme yapılmaz.`,
      submit: "Geri al",
      started: "Geri alma başlatıldı",
    },
    overview: {
      sites: "Siteler",
      sitesDescription:
        "Bu aboneliğin Git deposundan dağıtılan siteleri. Bir alan adının menüsünden depo bağla.",
      columns: {
        site: "Site",
        repository: "Depo",
        branch: "Dal",
        subdir: "Alt klasör",
        last: "Son dağıtım",
      },
      noDeployment: "Hiç dağıtılmadı",
      settings: "Git ayarları",
      deployFor: (domain: string) => `${domain} dağıt`,
      emptyTitle: "Henüz Git'ten dağıtılan site yok",
      emptyDescription:
        "Alan adları sekmesinde bir alan adını açıp ona depo bağla. Birkaç site aynı depoyu, her biri kendi alt klasörüyle kullanabilir.",
      openDomains: "Alan adlarını aç",
      deploymentsDescription: "Tüm sitelerdeki son dağıtımlar.",
    },
    sharedEnv: {
      title: "Ortak ortam",
      description:
        "Bu aboneliğin tüm sitelerinin derlemede ve node uygulamalarında aldığı değişkenler. Sitenin kendi tanımladığı değişken önceliklidir.",
      saved: "Ortak değişkenler kaydedildi",
      savedRestarted: (apps: string[]) =>
        `Ortak değişkenler kaydedildi. Yeniden başlatıldı: ${apps.join(", ")}.`,
      hint: "Gizli değerler bir daha gösterilmez ve dağıtım günlüklerinde maskelenir. Kaydetmek node uygulamalarını yeniden başlatır.",
      submit: "Değişkenleri kaydet",
    },
    log: {
      title: (id: number) => `Dağıtım #${id}`,
      empty: "Henüz çıktı yok.",
      loading: "Günlük yükleniyor…",
      commit: "Commit",
      started: "Başlangıç",
      duration: "Süre",
      triggeredBy: "Tetikleyen",
    },
    build: {
      label: "Derleme",
      none: "Derleme adımı yok: depo olduğu gibi yayınlanır.",
      publishes: (dir: string) =>
        dir === "." ? "Deponun tamamı yayınlanır" : `${dir}/ yayınlanır`,
      runsIn: (dir: string) =>
        dir === "." ? "Depo klasöründe çalışır" : `${dir}/ içinde çalışır`,
      variables: (n: number) => `${n} değişken`,
      configure: "Ayarla",
      saved: "Derleme ayarları kaydedildi",
      title: "Derleme ayarları",
      description:
        "Komut her çekimden sonra yeni bir sürümde site kullanıcısı olarak çalışır. Canlı site yalnızca başarılı olursa değişir.",
      command: "Derleme komutu",
      commandPlaceholder: "npm ci && npm run build",
      commandHint:
        "Derlemeden yayınlamak için boş bırak. Gizli değerleri buraya değil değişkenlere yaz.",
      publishDir: "Yayın klasörü",
      publishDirPlaceholder: "dist",
      publishDirHint:
        "Sitenin klasöründen belge kök dizinine kopyalanan klasör; ör. dist, public ya da tamamı için .",
      workingDir: "Çalışma dizini",
      workingDirHint:
        "Node uygulamasının çalıştığı klasör (sitenin klasörüne göre); ör. . ya da dist.",
      detect: "Algıla",
      detecting: "Depo okunuyor…",
      detected: (label: string) => `Algılandı: ${label}`,
      apply: "Öneriyi kullan",
      noBuild: "derleme yok",
      staticFiles: "Statik dosyalar",
      variablesTitle: "Derleme değişkenleri",
      variablesHint:
        "Derleme komutuna verilir; aboneliğin ortak ortamının üstüne biner, buradaki değişken önceliklidir. Gizli değerler bir daha gösterilmez ve dağıtım günlüklerinde maskelenir.",
      addVariable: "Değişken ekle",
      key: "Ad",
      value: "Değer",
      secret: "Gizli",
      type: "Tür",
      plain: "Düz",
      secretKept: "Gizli değer korunuyor",
      remove: (key: string) => `${key || "Değişkeni"} kaldır`,
      submit: "Kaydet",
      notes: {
        next_server:
          "Dosya olarak yalnızca statik export (next.config içinde output: 'export') yayınlanabilir; Next.js sunucusu node çalışma ortamı ister.",
        nuxt_server:
          "Statik barındırma için nuxt generate gerekir; Nuxt sunucusu node çalışma ortamı ister.",
        sveltekit_adapter:
          "Dosyalar yalnızca @sveltejs/adapter-static ile yayınlanabilir.",
        node_publish_dir:
          "Yayın klasörünü kontrol et: derleme betiğinin çıktıyı yazdığı yer olmalı.",
        missing_build_script: 'package.json içinde henüz "build" betiği yok.',
        missing_generate_script:
          'package.json içinde henüz "generate" betiği yok.',
        docroot_public:
          "Alan adının belge kök dizinini httpdocs/public olarak ayarla.",
        needs_composer: "Sunucuda composer gerekir.",
        needs_hugo: "Sunucuda hugo gerekir.",
      } as Record<string, string>,
    },
  },
})
