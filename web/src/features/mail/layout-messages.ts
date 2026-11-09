import { defineMessages } from "@/i18n"

export const layoutMessages = defineMessages({
  en: {
    badge: "Plesk layout",
    action: "Client layout",
    label: "Client layout",
    options: {
      metrial: "metrial (folders at the top, Junk)",
      plesk: "Plesk (folders under INBOX., Spam, Plesk POP3 ids)",
    },
    hint: "Plesk keeps the mail clients of a mailbox moved from Plesk working unchanged.",
    warningLead: "Mail clients see moved folders.",
    warning:
      "Changing it on a mailbox in use looks to its mail clients like moved folders: they may download mail again or lose local folder settings.",
    title: "Change client layout",
    submit: "Save",
  },
  tr: {
    badge: "Plesk düzeni",
    action: "İstemci düzeni",
    label: "İstemci düzeni",
    options: {
      metrial: "metrial (klasörler en üstte, Junk)",
      plesk: "Plesk (klasörler INBOX. altında, Spam, Plesk POP3 kimlikleri)",
    },
    hint: "Plesk, Plesk'ten taşınan bir posta kutusunun posta istemcilerinin değişmeden çalışmasını sağlar.",
    warningLead: "Posta istemcileri klasörleri taşınmış görür.",
    warning:
      "Kullanımdaki bir posta kutusunda değiştirmek, posta istemcilerine klasörler taşınmış gibi görünür: postaları yeniden indirebilir ya da yerel klasör ayarlarını kaybedebilirler.",
    title: "İstemci düzenini değiştir",
    submit: "Kaydet",
  },
})
