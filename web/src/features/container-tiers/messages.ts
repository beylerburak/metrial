import { defineRecordMessages } from "@/i18n"

export const containerTiersMessages = defineRecordMessages((w) => ({
  en: {
    tiers: {
      standard: "Standard",
      extended: "Extended",
      trusted: "Trusted",
    },
    hints: {
      standard:
        "Rootless Podman with the default capabilities and seccomp profile.",
      extended:
        "Adds TUN/FUSE devices, SYS_ADMIN inside the user namespace, nested sandboxes and higher ulimits. Still rootless.",
      trusted:
        "Rootful Podman, unconfined seccomp and AppArmor, any capability and host devices.",
    },
    needs: (tier: string) => `Needs ${tier}`,
    rootful: "Rootful",
    ofSubscription: (tier: string) => `${w.Project} tier: ${tier}`,
    exceeds: (need: string, ceiling: string) =>
      `These settings need the ${need} container tier, but the ${w.project} allows ${ceiling}. Saving will be refused until an admin raises the tier.`,
  },
  tr: {
    tiers: {
      standard: "Standart",
      extended: "Genişletilmiş",
      trusted: "Güvenilir",
    },
    hints: {
      standard: "Varsayılan yetkiler ve seccomp profiliyle rootless Podman.",
      extended:
        "TUN/FUSE cihazları, kullanıcı ad alanı içinde SYS_ADMIN, iç içe sandbox'lar ve daha yüksek ulimit'ler ekler. Yine rootless.",
      trusted:
        "Rootful Podman, kısıtsız seccomp ve AppArmor, her yetki ve sunucu cihazları.",
    },
    needs: (tier: string) => `${tier} gerekir`,
    rootful: "Rootful",
    ofSubscription: (tier: string) => `${w.Proje} seviyesi: ${tier}`,
    exceeds: (need: string, ceiling: string) =>
      `Bu ayarlar ${need} konteyner seviyesi gerektiriyor, ${w.proje} ise ${ceiling} seviyesine izin veriyor. Bir yönetici seviyeyi yükseltene kadar kayıt reddedilir.`,
  },
}))
