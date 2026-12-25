import { defineMessages } from "@/i18n"

import type { Stack } from "./types"

export const stacksMessages = defineMessages({
  en: {
    title: "Stacks",
    description:
      "Docker Compose stacks run as rootless Podman pods under the subscription's user. Route a domain to one of their services.",
    containersOff:
      "Podman is not enabled on this server, so stacks can't run (run the installer again with --containers).",
    newStack: "New stack",
    search: "Search stacks",
    empty: "No stacks yet",
    emptyHint:
      "Paste a compose file or take one from a site's git release to run several containers together.",
    columns: {
      name: "Stack",
      services: "Services",
      routes: "Routes",
      desired: "Desired",
      state: "State",
      tier: "Tier",
    },
    serviceCount: (n: number) => (n === 1 ? "1 service" : `${n} services`),
    noRoutes: "Not exposed",
    desired: { up: "Up", down: "Down" },
    sourceLabel: (stack: Pick<Stack, "source" | "site" | "file">) =>
      stack.source === "git" && stack.site
        ? `${stack.site.domain}:${stack.file}`
        : "Pasted compose file",
    yes: "Yes",
    no: "No",
    limit: (mb: number) => `${mb} MB limit`,
    restart: (policy: string, isDefault: boolean) =>
      isDefault ? `restart: ${policy} (default)` : `restart: ${policy}`,
    states: { unknown: "Unknown" },
    warnings: "Warnings",
    lastError: "Last error",
    folder: (folder: string) => `Stack folder: ${folder}`,
    tabs: { overview: "Overview", settings: "Settings", logs: "Logs" },
    actions: {
      up: "Up",
      down: "Down",
      restart: "Restart",
      pull: "Pull",
      rebuild: "Rebuild",
    },
    toasts: {
      created: "Stack created",
      updated: "Stack saved",
      up: "Stack started",
      down: "Stack stopped",
      restart: "Stack restarted",
      pull: "Images pulled",
      rebuild: "Stack rebuilt",
      exposed: "Domain routed to the stack",
      unexposed: "Route removed",
      removed: "Stack removed",
    },
    new: {
      title: "New stack",
      description: "Create a Docker Compose stack.",
      submit: "Create stack",
    },
    check: {
      button: "Check",
      title: "Services this file would run",
      description: (n: number) =>
        n === 1
          ? "1 service, nothing started yet."
          : `${n} services, nothing started yet.`,
    },
    form: {
      name: "Name",
      namePlaceholder: "shop",
      nameHint:
        "Lowercase letters, digits and dashes. Names the pod and its folder.",
      sourceSection: {
        title: "Compose file",
        description: "Where the stack's compose file comes from.",
      },
      source: "Source",
      sources: { raw: "Paste compose file", git: "From a site's git release" },
      yaml: "Compose file (YAML)",
      yamlPlaceholder:
        "services:\n  web:\n    image: nginx:alpine\n    ports:\n      - 8080:80",
      yamlHint:
        "Privileged mode, host networking, device mounts and bind mounts outside the stack folder are refused.",
      site: "Site",
      sitePlaceholder: "Choose a domain",
      siteHint: "The file is read from this site's current git release.",
      file: "File path",
      fileHint:
        "Relative to the release, e.g. compose.yaml or deploy/compose.yaml.",
      envSection: {
        title: "Environment variables",
        description:
          "Passed to the compose file as variables. Secret values are write-only.",
      },
      redeploy: "Redeploy on deploy",
      redeployHint:
        "Rebuild the stack whenever the site deploys a new release.",
      start: "Start after creating",
      startHint: "Build and start the stack right away.",
    },
    services: {
      title: "Services",
      description: "Containers of the pod and their state.",
      empty: "No services",
      columns: {
        service: "Service / image",
        ports: "Ports",
        dependsOn: "Depends on",
        healthcheck: "Health",
        state: "State",
        memory: "Memory",
      },
    },
    routes: {
      title: "Routes",
      description: "Domains and path prefixes served by this stack.",
      empty: "No routes",
      emptyHint: "Expose a service on one of the subscription's domains.",
      domain: "Domain",
      target: "Service",
      expose: "Expose",
      remove: (domain: string) => `Remove route for ${domain}`,
      replacesPath: "Saving replaces the existing route for this path.",
      exposeTitle: "Expose a service",
      exposeDescription: "Serve a domain from one of the stack's services.",
      exposeSubmit: "Expose",
      domainPlaceholder: "Choose a domain",
      servicePlaceholder: "Choose a service",
      service: "Service",
      port: "Container port",
      portHint: "The port the service listens on inside its container.",
      replaces: "routed to this stack",
      path: "Path",
      pathHint:
        "/ serves the whole domain. A prefix like /api/ goes to this service while / stays on the domain's root route (add that first).",
      strip: "Strip prefix",
      stripHint: "/api/users reaches the service as /users.",
      stripBadge: "strip",
      pathRoutes: (n: number) => `+${n} ${n === 1 ? "path" : "paths"}`,
    },
    logs: {
      service: "Service",
      allServices: "All services",
      lines: "Lines",
      linesOption: (n: number) => `${n} lines`,
      refresh: "Refresh",
      empty: "No log lines",
      emptyHint: "The stack has not written anything yet.",
    },
    settings: {
      redeploy: "Redeploy on deploy",
      redeployHint:
        "Rebuild the stack whenever the site deploys a new release.",
      rebuildHint: "Saving rebuilds the running stack.",
      removeTitle: "Remove stack",
      removeHint: "Stops the pod and deletes the stack and its routes.",
      remove: "Remove stack",
      removeDialog: {
        title: "Remove this stack?",
        description: "This can't be undone.",
        consequences: [
          "The pod and its containers are stopped and removed.",
          "Its domain routes are deleted.",
          "Its environment and stack folder are deleted.",
        ],
        confirm: (name: string) => `Type ${name} to confirm`,
        submit: "Remove stack",
      },
    },
  },
  tr: {
    title: "Stack'ler",
    description:
      "Docker Compose stack'leri, aboneliğin kullanıcısı altında rootless Podman pod'u olarak çalışır. Bir alan adını servislerinden birine yönlendir.",
    containersOff:
      "Bu sunucuda Podman etkin değil, stack'ler çalışamaz (kurulum betiğini --containers ile yeniden çalıştır).",
    newStack: "Yeni stack",
    search: "Stack ara",
    empty: "Henüz stack yok",
    emptyHint:
      "Birkaç konteyneri birlikte çalıştırmak için bir compose dosyası yapıştır veya sitenin git sürümünden al.",
    columns: {
      name: "Stack",
      services: "Servisler",
      routes: "Yönlendirmeler",
      desired: "Hedef",
      state: "Durum",
      tier: "Seviye",
    },
    serviceCount: (n: number) => `${n} servis`,
    noRoutes: "Yayında değil",
    desired: { up: "Açık", down: "Kapalı" },
    sourceLabel: (stack: Pick<Stack, "source" | "site" | "file">) =>
      stack.source === "git" && stack.site
        ? `${stack.site.domain}:${stack.file}`
        : "Yapıştırılan compose dosyası",
    yes: "Evet",
    no: "Hayır",
    limit: (mb: number) => `${mb} MB sınır`,
    restart: (policy: string, isDefault: boolean) =>
      isDefault
        ? `yeniden başlatma: ${policy} (varsayılan)`
        : `yeniden başlatma: ${policy}`,
    states: { unknown: "Bilinmiyor" },
    warnings: "Uyarılar",
    lastError: "Son hata",
    folder: (folder: string) => `Stack klasörü: ${folder}`,
    tabs: { overview: "Genel", settings: "Ayarlar", logs: "Loglar" },
    actions: {
      up: "Başlat",
      down: "Durdur",
      restart: "Yeniden başlat",
      pull: "İmajları çek",
      rebuild: "Yeniden derle",
    },
    toasts: {
      created: "Stack oluşturuldu",
      updated: "Stack kaydedildi",
      up: "Stack başlatıldı",
      down: "Stack durduruldu",
      restart: "Stack yeniden başlatıldı",
      pull: "İmajlar çekildi",
      rebuild: "Stack yeniden derlendi",
      exposed: "Alan adı stack'e yönlendirildi",
      unexposed: "Yönlendirme kaldırıldı",
      removed: "Stack silindi",
    },
    new: {
      title: "Yeni stack",
      description: "Docker Compose stack'i oluştur.",
      submit: "Stack oluştur",
    },
    check: {
      button: "Kontrol et",
      title: "Bu dosyanın çalıştıracağı servisler",
      description: (n: number) => `${n} servis, henüz bir şey başlatılmadı.`,
    },
    form: {
      name: "Ad",
      namePlaceholder: "shop",
      nameHint: "Küçük harf, rakam ve tire. Pod'a ve klasörüne ad olur.",
      sourceSection: {
        title: "Compose dosyası",
        description: "Stack'in compose dosyasının nereden geldiği.",
      },
      source: "Kaynak",
      sources: {
        raw: "Compose dosyası yapıştır",
        git: "Sitenin git sürümünden",
      },
      yaml: "Compose dosyası (YAML)",
      yamlPlaceholder:
        "services:\n  web:\n    image: nginx:alpine\n    ports:\n      - 8080:80",
      yamlHint:
        "Privileged mod, host ağı, cihaz bağlama ve stack klasörü dışındaki bind mount'lar reddedilir.",
      site: "Site",
      sitePlaceholder: "Bir alan adı seç",
      siteHint: "Dosya bu sitenin güncel git sürümünden okunur.",
      file: "Dosya yolu",
      fileHint:
        "Sürüme göre göreli, örn. compose.yaml veya deploy/compose.yaml.",
      envSection: {
        title: "Ortam değişkenleri",
        description:
          "Compose dosyasına değişken olarak verilir. Gizli değerler yalnızca yazılabilir.",
      },
      redeploy: "Deploy'da yeniden dağıt",
      redeployHint: "Site yeni bir sürüm yayınladığında stack'i yeniden derle.",
      start: "Oluşturduktan sonra başlat",
      startHint: "Stack'i hemen derle ve başlat.",
    },
    services: {
      title: "Servisler",
      description: "Pod'un konteynerleri ve durumları.",
      empty: "Servis yok",
      columns: {
        service: "Servis / imaj",
        ports: "Portlar",
        dependsOn: "Bağımlılık",
        healthcheck: "Sağlık",
        state: "Durum",
        memory: "Bellek",
      },
    },
    routes: {
      title: "Yönlendirmeler",
      description: "Bu stack'in sunduğu alan adları ve yol önekleri.",
      empty: "Yönlendirme yok",
      emptyHint: "Aboneliğin alan adlarından birinde bir servisi yayınla.",
      domain: "Alan adı",
      target: "Servis",
      expose: "Yayınla",
      remove: (domain: string) => `${domain} yönlendirmesini kaldır`,
      replacesPath: "Kaydetmek bu yolun mevcut yönlendirmesini değiştirir.",
      exposeTitle: "Servis yayınla",
      exposeDescription: "Bir alan adını stack'in servislerinden biriyle sun.",
      exposeSubmit: "Yayınla",
      domainPlaceholder: "Bir alan adı seç",
      servicePlaceholder: "Bir servis seç",
      service: "Servis",
      port: "Konteyner portu",
      portHint: "Servisin konteyner içinde dinlediği port.",
      replaces: "bu stack'e yönlendirilmiş",
      path: "Yol",
      pathHint:
        "/ tüm alan adını sunar. /api/ gibi bir önek bu servise gider, / alan adının kök yönlendirmesinde kalır (önce onu ekle).",
      strip: "Öneki kaldır",
      stripHint: "/api/users servise /users olarak ulaşır.",
      stripBadge: "önek yok",
      pathRoutes: (n: number) => `+${n} yol`,
    },
    logs: {
      service: "Servis",
      allServices: "Tüm servisler",
      lines: "Satır",
      linesOption: (n: number) => `${n} satır`,
      refresh: "Yenile",
      empty: "Log satırı yok",
      emptyHint: "Stack henüz bir şey yazmadı.",
    },
    settings: {
      redeploy: "Deploy'da yeniden dağıt",
      redeployHint: "Site yeni bir sürüm yayınladığında stack'i yeniden derle.",
      rebuildHint: "Kaydetmek çalışan stack'i yeniden derler.",
      removeTitle: "Stack'i sil",
      removeHint: "Pod'u durdurur, stack'i ve yönlendirmelerini siler.",
      remove: "Stack'i sil",
      removeDialog: {
        title: "Bu stack silinsin mi?",
        description: "Bu işlem geri alınamaz.",
        consequences: [
          "Pod ve konteynerleri durdurulup silinir.",
          "Alan adı yönlendirmeleri silinir.",
          "Ortam değişkenleri ve stack klasörü silinir.",
        ],
        confirm: (name: string) => `Onaylamak için ${name} yaz`,
        submit: "Stack'i sil",
      },
    },
  },
})
