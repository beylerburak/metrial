import { defineMessages } from "@/i18n"

export const dnsProvidersMessages = defineMessages({
  en: {
    title: "DNS Providers",
    intro:
      "Credentials the panel uses to publish TXT records for wildcard certificates (DNS-01).",
    add: "New Provider",
    empty: {
      title: "No DNS providers yet",
      description:
        "Add a Cloudflare API token to issue and renew wildcard certificates automatically. Without one, the record is shown and you verify it by hand.",
    },
    search: "Search by name",
    columns: {
      name: "Name",
      kind: "Type",
      credentials: "Credentials",
      domains: "Domains",
    },
    kinds: {
      cloudflare: "Cloudflare",
      manual: "Manual",
      challtestsrv: "Test Server",
    } as Record<string, string>,
    stored: "Token stored",
    none: "None",
    actionsFor: (name: string) => `Actions for ${name}`,
    edit: "Edit",
    test: "Test Credentials",
    remove: "Delete",
    created: (name: string) => `DNS provider ${name} created`,
    saved: (name: string) => `DNS provider ${name} saved`,
    removed: (name: string) => `DNS provider ${name} deleted`,
    testOk: (name: string) => `${name}: credentials are valid`,
    testFailed: (name: string, message: string) => `${name}: ${message}`,
    removeDialog: {
      title: (name: string) => `Delete ${name}?`,
      description:
        "The stored token is deleted. Providers that domains still use cannot be deleted.",
      submit: "Delete Provider",
    },
    form: {
      createTitle: "New DNS Provider",
      editTitle: (name: string) => `Edit ${name}`,
      description: "Tokens are stored encrypted and never shown again.",
      name: "Name",
      kind: "Type",
      token: "API Token",
      tokenHint: "A Cloudflare API token scoped to Zone:DNS:Edit.",
      tokenKeep: "Leave empty to keep the stored token.",
      manualHint:
        "The TXT record is shown when you issue the certificate; you add it at your DNS and press Verify.",
      submit: "Create Provider",
      save: "Save",
      duplicate: "A provider with this name already exists.",
    },
  },
  tr: {
    title: "DNS Sağlayıcıları",
    intro:
      "Panelin wildcard sertifikalar (DNS-01) için TXT kaydı yayımlamakta kullandığı kimlik bilgileri.",
    add: "Yeni Sağlayıcı",
    empty: {
      title: "Henüz DNS sağlayıcısı yok",
      description:
        "Wildcard sertifikaları otomatik almak ve yenilemek için bir Cloudflare API token'ı ekle. Eklemezsen kayıt gösterilir ve elle doğrularsın.",
    },
    search: "Ada göre ara",
    columns: {
      name: "Ad",
      kind: "Tür",
      credentials: "Kimlik Bilgisi",
      domains: "Alan Adları",
    },
    kinds: {
      cloudflare: "Cloudflare",
      manual: "Elle",
      challtestsrv: "Test Sunucusu",
    } as Record<string, string>,
    stored: "Token kayıtlı",
    none: "Yok",
    actionsFor: (name: string) => `${name} işlemleri`,
    edit: "Düzenle",
    test: "Kimlik Bilgisini Test Et",
    remove: "Sil",
    created: (name: string) => `${name} DNS sağlayıcısı oluşturuldu`,
    saved: (name: string) => `${name} DNS sağlayıcısı kaydedildi`,
    removed: (name: string) => `${name} DNS sağlayıcısı silindi`,
    testOk: (name: string) => `${name}: kimlik bilgileri geçerli`,
    testFailed: (name: string, message: string) => `${name}: ${message}`,
    removeDialog: {
      title: (name: string) => `${name} silinsin mi?`,
      description:
        "Kayıtlı token silinir. Alan adlarının kullandığı sağlayıcılar silinemez.",
      submit: "Sağlayıcıyı Sil",
    },
    form: {
      createTitle: "Yeni DNS Sağlayıcısı",
      editTitle: (name: string) => `${name} düzenle`,
      description: "Token'lar şifreli saklanır ve bir daha gösterilmez.",
      name: "Ad",
      kind: "Tür",
      token: "API Token'ı",
      tokenHint: "Zone:DNS:Edit yetkili bir Cloudflare API token'ı.",
      tokenKeep: "Kayıtlı token'ı korumak için boş bırak.",
      manualHint:
        "Sertifika alırken TXT kaydı gösterilir; DNS'ine eklersin ve Doğrula'ya basarsın.",
      submit: "Sağlayıcı Oluştur",
      save: "Kaydet",
      duplicate: "Bu adla bir sağlayıcı zaten var.",
    },
  },
})
