import { defineMessages } from "@/i18n"

export const doctorMessages = defineMessages({
  en: {
    title: "Diagnostics",
    description:
      "Checks whether this installation is ready for production: panel settings, database, secret key and server.",
    rerun: "Run again",
    summary: {
      pass: (n: number) => `${n} passed`,
      warn: (n: number) => `${n} warnings`,
      fail: (n: number) => `${n} failed`,
    },
    ok: "Ready: no check failed.",
    notOk: "Not ready: fix the failed checks.",
    columns: { status: "Status", check: "Check", result: "Result" },
    status: { pass: "Passed", warn: "Warning", fail: "Failed" },
    hint: "Hint",
    search: "Search checks...",
    filterStatus: "Status",
    empty: {
      title: "No checks yet",
      description: "Run the diagnostics to see the state of this installation.",
    },
  },
  tr: {
    title: "Tanılama",
    description:
      "Kurulumun canlıya hazır olup olmadığını denetler: panel ayarları, veritabanı, gizli anahtar ve sunucu.",
    rerun: "Yeniden çalıştır",
    summary: {
      pass: (n: number) => `${n} başarılı`,
      warn: (n: number) => `${n} uyarı`,
      fail: (n: number) => `${n} hatalı`,
    },
    ok: "Hazır: hatalı denetim yok.",
    notOk: "Hazır değil: hatalı denetimleri düzelt.",
    columns: { status: "Durum", check: "Denetim", result: "Sonuç" },
    status: { pass: "Başarılı", warn: "Uyarı", fail: "Hatalı" },
    hint: "İpucu",
    search: "Denetim ara...",
    filterStatus: "Durum",
    empty: {
      title: "Henüz denetim yok",
      description: "Bu kurulumun durumunu görmek için tanılamayı çalıştır.",
    },
  },
})
