import { defineMessages } from "@/i18n"

export const servicesMessages = defineMessages({
  en: {
    title: "Services",
    pageDescription: "Server services the panel manages and monitors.",
    refresh: "Refresh",
    devModeLead: "Development mode.",
    devMode:
      "States are unknown and actions are only simulated. Set METRIAL_SYSTEM=1 on a server.",
    empty: {
      title: "No services",
      description: "None of the services the panel manages is installed.",
    },
    search: "Search by service name",
    columns: {
      name: "Service",
      state: "Status",
      version: "Version",
      uptime: "Uptime",
    },
    states: {
      active: "Running",
      inactive: "Stopped",
      failed: "Failed",
      activating: "Starting",
      deactivating: "Stopping",
      reloading: "Reloading",
      not_installed: "Not installed",
      unknown: "Unknown",
    } as Record<string, string>,
    duration: { d: "d", h: "h", m: "m" },
    verbs: {
      start: "Start",
      stop: "Stop",
      restart: "Restart",
      reload: "Reload",
    },
    test: "Test config",
    actionsFor: (name: string) => `Actions for ${name}`,
    simulated: (text: string) => `${text} (simulated)`,
    done: {
      start: (name: string) => `${name} started`,
      stop: (name: string) => `${name} stopped`,
      restart: (name: string) => `${name} restarted`,
      reload: (name: string) => `${name} reloaded`,
    },
    confirm: {
      stop: {
        title: (name: string) => `Stop ${name}?`,
        description:
          "Everything that depends on it stops working until you start it again.",
      },
      restart: {
        title: (name: string) => `Restart ${name}?`,
        description: "Open connections are dropped while the service restarts.",
      },
    },
    testDialog: {
      title: (name: string) => `Config test: ${name}`,
      running: "Testing the configuration...",
      ok: "The configuration is valid.",
      failed: "The configuration has errors.",
      noOutput: "(no output)",
      close: "Close",
      again: "Run again",
    },
  },
  tr: {
    title: "Servisler",
    pageDescription: "Panelin yönettiği ve izlediği sunucu servisleri.",
    refresh: "Yenile",
    devModeLead: "Geliştirme modu.",
    devMode:
      "Durumlar bilinmiyor ve işlemler yalnızca simüle edilir. Sunucuda METRIAL_SYSTEM=1 ayarla.",
    empty: {
      title: "Servis yok",
      description: "Panelin yönettiği servislerin hiçbiri kurulu değil.",
    },
    search: "Servis adına göre ara",
    columns: {
      name: "Servis",
      state: "Durum",
      version: "Sürüm",
      uptime: "Çalışma süresi",
    },
    states: {
      active: "Çalışıyor",
      inactive: "Durdu",
      failed: "Hatalı",
      activating: "Başlıyor",
      deactivating: "Duruyor",
      reloading: "Yenileniyor",
      not_installed: "Kurulu değil",
      unknown: "Bilinmiyor",
    } as Record<string, string>,
    duration: { d: "g", h: "sa", m: "dk" },
    verbs: {
      start: "Başlat",
      stop: "Durdur",
      restart: "Yeniden başlat",
      reload: "Yeniden yükle",
    },
    test: "Yapılandırmayı test et",
    actionsFor: (name: string) => `${name} için işlemler`,
    simulated: (text: string) => `${text} (simüle edildi)`,
    done: {
      start: (name: string) => `${name} başlatıldı`,
      stop: (name: string) => `${name} durduruldu`,
      restart: (name: string) => `${name} yeniden başlatıldı`,
      reload: (name: string) => `${name} yeniden yüklendi`,
    },
    confirm: {
      stop: {
        title: (name: string) => `${name} durdurulsun mu?`,
        description: "Ona bağlı her şey, yeniden başlatana kadar çalışmaz.",
      },
      restart: {
        title: (name: string) => `${name} yeniden başlatılsın mı?`,
        description: "Servis yeniden başlarken açık bağlantılar kopar.",
      },
    },
    testDialog: {
      title: (name: string) => `Yapılandırma testi: ${name}`,
      running: "Yapılandırma test ediliyor...",
      ok: "Yapılandırma geçerli.",
      failed: "Yapılandırmada hata var.",
      noOutput: "(çıktı yok)",
      close: "Kapat",
      again: "Yeniden çalıştır",
    },
  },
})
