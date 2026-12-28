import { defineRecordMessages } from "@/i18n"

import type { QueueReason } from "./types"

export const buildsMessages = defineRecordMessages((w) => ({
  en: {
    memory: {
      label: "Build Memory",
      change: "Change",
      effective: (mb: string) => mb,
      defaultSetting: "Server Default",
      ownSetting: "Set for This Site",
      peak: (mb: string) => `learned peak ${mb}`,
      noPeak: "no peak learned yet",
      title: "Build Memory",
      description:
        "The most memory a build of this site may use. A build that needs more is stopped; builds wait in the queue until this much is free.",
      field: "Memory (MB)",
      hint: (min: number) =>
        `At least ${min} MB and at most the server's memory. Leave the default to use the server setting.`,
      useDefault: "Use Default",
      save: "Save",
      saved: "Build memory saved",
      reset: "Build memory reset to the default",
    },
    queue: {
      queued: (position: number) => `Queued · #${position}`,
      oom: "Out of Memory",
      oomHint:
        "The build ran out of memory. Raise the build memory of this site and deploy again.",
      reason: {
        slots: "All build slots are busy",
        subscription: `The ${w.project}'s build limit is reached`,
        group: "Another site of the repository warms the cache first",
        memory: "Waiting for memory",
        queue: "Behind a build that is waiting for memory",
      } as Record<QueueReason, string>,
      memoryDetail: (need: string, free: string) =>
        `Waiting for memory (needs ${need}, ${free} free)`,
      logPeak: "Build Memory",
      logPeakValue: (peak: string, cap: string) => `peak ${peak} of ${cap}`,
    },
    page: {
      title: "Builds",
      description:
        "How many builds run at once and how much memory they may use.",
      server: (cores: number, total: string, available: string) =>
        `Server: ${cores} CPU cores, ${total} memory, ${available} available.`,
      automatic: (value: string) => `Automatic (${value})`,
      fields: {
        build_concurrency: {
          label: "Builds at Once",
          description:
            "Builds that may run at the same time on this server. Empty = automatic.",
        },
        build_concurrency_subscription: {
          label: "Builds at Once per Site",
          description: "Builds one site may run at the same time.",
        },
        build_memory_reserve_mb: {
          label: "Memory Kept Free (MB)",
          description:
            "Memory builds never take, so the server and sites stay responsive. Empty = automatic.",
        },
        build_memory_default_mb: {
          label: "Default Build Memory (MB)",
          description:
            "Memory cap of a build when the site has no setting of its own. Empty = automatic.",
        },
      } as Record<string, { label: string; description: string }>,
    },
    list: {
      title: "Build Queue",
      description: "Running and waiting builds across the server.",
      columns: {
        site: "Site",
        kind: "Kind",
        status: "Status",
        memory: "Memory",
        since: "Since",
      },
      kind: { git: "Git", container: "Container" },
      running: "Running",
      waiting: (position: number | null) =>
        position === null ? "Queued" : `Queued · #${position}`,
      memory: (now: string | null, expected: string, cap: string) =>
        `${now ?? "—"} now · ${expected} expected · ${cap} cap`,
      emptyTitle: "No builds right now",
      emptyDescription: "Running and waiting builds show up here.",
      search: "Search builds",
    },
  },
  tr: {
    memory: {
      label: "Derleme Belleği",
      change: "Değiştir",
      effective: (mb: string) => mb,
      defaultSetting: "Sunucu Varsayılanı",
      ownSetting: "Bu Site İçin Ayarlı",
      peak: (mb: string) => `öğrenilen tepe ${mb}`,
      noPeak: "henüz tepe değeri öğrenilmedi",
      title: "Derleme Belleği",
      description:
        "Bu sitenin bir derlemesinin kullanabileceği en fazla bellek. Daha fazlasına ihtiyaç duyan derleme durdurulur; derlemeler bu kadar bellek boşalana dek kuyrukta bekler.",
      field: "Bellek (MB)",
      hint: (min: number) =>
        `En az ${min} MB, en çok sunucunun belleği kadar. Sunucu ayarını kullanmak için varsayılanı seç.`,
      useDefault: "Varsayılanı Kullan",
      save: "Kaydet",
      saved: "Derleme belleği kaydedildi",
      reset: "Derleme belleği varsayılana döndü",
    },
    queue: {
      queued: (position: number) => `Kuyrukta · #${position}`,
      oom: "Bellek Yetmedi",
      oomHint:
        "Derleme belleği aştı. Bu sitenin derleme belleğini artırıp yeniden dağıt.",
      reason: {
        slots: "Tüm derleme yuvaları dolu",
        subscription: `${w.Projenin} derleme sınırına ulaşıldı`,
        group: "Deponun başka bir sitesi önce önbelleği ısıtıyor",
        memory: "Bellek bekleniyor",
        queue: "Bellek bekleyen bir derlemenin arkasında",
      } as Record<QueueReason, string>,
      memoryDetail: (need: string, free: string) =>
        `Bellek bekleniyor (${need} gerekli, ${free} boş)`,
      logPeak: "Derleme Belleği",
      logPeakValue: (peak: string, cap: string) => `tepe ${peak} / ${cap}`,
    },
    page: {
      title: "Derlemeler",
      description:
        "Aynı anda kaç derlemenin çalışacağı ve ne kadar bellek kullanabileceği.",
      server: (cores: number, total: string, available: string) =>
        `Sunucu: ${cores} CPU çekirdeği, ${total} bellek, ${available} kullanılabilir.`,
      automatic: (value: string) => `Otomatik (${value})`,
      fields: {
        build_concurrency: {
          label: "Aynı Anda Derleme",
          description:
            "Bu sunucuda aynı anda çalışabilecek derleme sayısı. Boş = otomatik.",
        },
        build_concurrency_subscription: {
          label: "Site Başına Aynı Anda Derleme",
          description:
            "Bir sitenin aynı anda çalıştırabileceği derleme sayısı.",
        },
        build_memory_reserve_mb: {
          label: "Boş Tutulan Bellek (MB)",
          description:
            "Sunucu ve siteler yanıt vermeye devam etsin diye derlemelerin dokunmadığı bellek. Boş = otomatik.",
        },
        build_memory_default_mb: {
          label: "Varsayılan Derleme Belleği (MB)",
          description:
            "Sitenin kendi ayarı yoksa bir derlemenin bellek sınırı. Boş = otomatik.",
        },
      } as Record<string, { label: string; description: string }>,
    },
    list: {
      title: "Derleme Kuyruğu",
      description: "Sunucudaki çalışan ve bekleyen derlemeler.",
      columns: {
        site: "Site",
        kind: "Tür",
        status: "Durum",
        memory: "Bellek",
        since: "Başlangıç",
      },
      kind: { git: "Git", container: "Konteyner" },
      running: "Çalışıyor",
      waiting: (position: number | null) =>
        position === null ? "Kuyrukta" : `Kuyrukta · #${position}`,
      memory: (now: string | null, expected: string, cap: string) =>
        `şimdi ${now ?? "—"} · beklenen ${expected} · sınır ${cap}`,
      emptyTitle: "Şu an derleme yok",
      emptyDescription: "Çalışan ve bekleyen derlemeler burada görünür.",
      search: "Derleme ara",
    },
  },
}))
