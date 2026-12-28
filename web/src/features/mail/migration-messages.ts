import { defineMessages } from "@/i18n"

export const migrationMessages = defineMessages({
  en: {
    tabs: { server: "Server", migration: "Moving Mail" },
    description:
      "Move customers' mail from an old server to this one, domain by domain, without changing any client settings.",
    states: {
      remote: "On Old Server",
      syncing: "Moving",
      final: "Moving (Last Copy)",
      local: "Moved",
    },
    badge: {
      remote: "On Old Server",
      moving: "Moving...",
      local: "Moved",
      error: (message: string) => `Last copy failed: ${message}`,
    },
    hosts: {
      title: "Mail Host Aliases",
      description:
        "Extra names the mail server answers with a valid certificate, e.g. mail.<old server>. Each needs a certificate before its DNS moves here, or mail programs will warn.",
      add: "Add Host Name",
      search: "Search host names",
      empty: {
        title: "No host aliases",
        description:
          "Add the old server's mail name (such as mail.example.com) so mail programs keep working after its DNS points here.",
      },
      columns: {
        name: "Host Name",
        certificate: "Certificate",
        expires: "Expires",
      },
      noCertificate: "No Certificate",
      certSource: {
        dns01: "DNS-01",
        upload: "Uploaded",
        import: "Copied from Old Server",
      },
      menu: (name: string) => `Actions for ${name}`,
      issue: "Get Certificate (DNS-01)",
      upload: "Upload Certificate",
      importCert: "Copy from Old Server",
      remove: "Remove",
      create: {
        title: "Add Mail Host Name",
        description:
          "A name the mail server should answer to, for example mail.old-server.com.",
        name: "Host Name",
        submit: "Add Host Name",
      },
      issueDialog: {
        title: (name: string) => `Get a Certificate for ${name}`,
        description:
          "Let's Encrypt checks the name with a DNS record created through a DNS provider, so the name does not have to point here yet.",
        provider: "DNS Provider",
        none: "No DNS provider with credentials yet. Add one under Tools & Settings.",
        submit: "Get Certificate",
      },
      uploadDialog: {
        title: (name: string) => `Upload a Certificate for ${name}`,
        description:
          "Paste the private key and the certificate chain (leaf first) in PEM format.",
        key: "Private Key (PEM)",
        chain: "Certificate Chain (PEM)",
        submit: "Upload",
      },
      importDialog: {
        title: (name: string) => `Copy the Certificate of ${name}`,
        description:
          "Copies the certificate files from the old server over the SSH connection of an import source.",
        source: "Import Source",
        none: "No import source yet. Connect the old server under Tools & Settings > Import.",
        submit: "Copy Certificate",
      },
      removeDialog: {
        title: (name: string) => `Remove ${name}?`,
        description:
          "The mail server stops answering to this name and its certificate is deleted.",
        submit: "Remove",
      },
      toasts: {
        created: (name: string) => `${name} added.`,
        removed: (name: string) => `${name} removed.`,
        issued: (name: string) => `Certificate for ${name} issued.`,
        uploaded: (name: string) => `Certificate for ${name} uploaded.`,
        imported: (name: string) => `Certificate for ${name} copied.`,
      },
    },
    sources: {
      title: "Source Mail Servers",
      description:
        "Old mail servers. Logins are proxied to them, outgoing mail is relayed through them and the final copy reads from them. The source must trust this server's IP address for relaying on port 25, or you give a relay login.",
      add: "Add Source",
      search: "Search sources",
      empty: {
        title: "No source mail servers",
        description:
          "Add the old server (for example your Plesk) before adding the domains you want to move.",
      },
      columns: {
        name: "Name",
        host: "Host",
        sync: "Copy Method",
        domains: "Domains",
      },
      syncMethods: {
        imap: "IMAP (Master User)",
        import: "Import Source (Files)",
        staged: "Pre-Copied Maildirs (Staged)",
      },
      domainCount: (n: number) => (n === 1 ? "1 domain" : `${n} domains`),
      menu: (name: string) => `Actions for ${name}`,
      edit: "Edit",
      test: "Test Connection",
      remove: "Remove",
      testOk: (name: string) => `${name}: all checks passed.`,
      testFailed: (name: string, detail: string) =>
        `${name}: ${detail || "a check failed"}`,
      testTitle: (name: string) => `Connection test for ${name}`,
      services: {
        imap: "IMAP",
        pop3: "POP3",
        smtp: "SMTP",
        relay: "Relay",
      },
      form: {
        createTitle: "Add Source Mail Server",
        editTitle: (name: string) => `Edit ${name}`,
        description:
          "Where logins are proxied, mail is relayed and the final copy is read from.",
        name: "Name",
        host: "Host or IP Address",
        hostHint: "The old server's address, for example 192.0.2.10.",
        imapPort: "IMAP Port",
        imapTls: "IMAP Security",
        pop3Port: "POP3 Port",
        pop3Tls: "POP3 Security",
        smtpPort: "SMTP Port",
        relayPort: "Relay Port",
        relayTls: "Relay Security",
        relayUser: "Relay Login",
        relayUserHint:
          "Optional. Without one, the source must trust this server's IP address on port 25. Needs security set to Encrypt. Empty removes it.",
        relayPassword: "Relay Password",
        passwordKeep: "Leave empty to keep the stored password.",
        verifyCert: "Verify the Source's Certificate",
        verifyCertHint:
          "Off by default: old servers often have self-signed certificates.",
        syncMethod: "Copy Method",
        masterUser: "Master User",
        masterUserHint:
          "The Dovecot master user on the old server; it reads every mailbox for the final copy. Empty removes it.",
        masterPassword: "Master Password",
        importSource: "Import Source",
        importSourceHint:
          "The SSH connection that copies the mail folders (Tools & Settings > Import).",
        noImportSource: "None",
        stagingDir: "Staging Folder",
        stagingDirHint:
          "A folder below /var/lib/metrial/mail-staging holding <domain>/<user>/Maildir, copied beforehand. With an import source, the cutover brings each domain up to date with rsync while its mail is held.",
        stagingImportHint:
          "Optional: with it, the cutover brings each domain up to date with rsync.",
        stored: "Password stored",
        submit: "Add Source",
        save: "Save",
        duplicate: "A source with this name already exists.",
        needsMaster: "The IMAP copy method needs a master user and password.",
        needsImport: "The import copy method needs an import source.",
        needsEncrypt: "A relay login requires relay security Encrypt.",
        advanced: "Ports and Security",
      },
      tls: { tls: "TLS", starttls: "STARTTLS", none: "None" },
      relayTls: { encrypt: "Encrypt", may: "If Offered", none: "None" },
      removeDialog: {
        title: (name: string) => `Remove ${name}?`,
        description:
          "A source that still has domains cannot be removed. Move or remove those domains first.",
        submit: "Remove",
      },
      toasts: {
        created: (name: string) => `${name} added.`,
        saved: (name: string) => `${name} saved.`,
        removed: (name: string) => `${name} removed.`,
      },
    },
    remote: {
      title: "Remote Domains",
      description:
        "Domains whose mail is still on an old server. Until the cutover, logins are proxied and mail is relayed there; at the cutover the mailboxes are copied and mail is held here during the last copy.",
      add: "Add Domain",
      search: "Search domains",
      empty: {
        title: "No remote domains",
        description:
          "Add a domain that still has its mail on an old server. Import its subscription first, then move it here.",
        needSource: "Add a source mail server first.",
      },
      columns: {
        name: "Domain",
        source: "Source",
        state: "State",
        mailboxes: "Mailboxes",
        lastSync: "Last Copy",
      },
      menu: (name: string) => `Actions for ${name}`,
      open: "Details",
      changeSource: "Change Source",
      cutover: "Move Here",
      rollback: "Send Back",
      remove: "Remove",
      needsSubscription: "Import the subscription first.",
      needsMailboxes: "Turn on mail and create mailboxes first.",
      create: {
        title: "Add Remote Domain",
        description: "A domain whose mail is still on an old server.",
        name: "Domain",
        source: "Source Mail Server",
        submit: "Add Domain",
      },
      editSource: {
        title: (name: string) => `Change Source of ${name}`,
        description: "Pick the old server that holds this domain's mail.",
        submit: "Save",
      },
      detail: {
        stateTitle: "Status",
        state: "State",
        source: "Source",
        mailboxes: "Mailboxes",
        lastSync: "Last Copy",
        cutoverAt: "Moved At",
        never: "Never",
        report: "Mailbox Copy Report",
        reportOk: "Copied",
        reportFailed: "Failed",
        dnsTitle: "DNS Records to Change",
        dnsDescription:
          "Change these records at the domain's DNS provider so mail arrives here directly.",
        dnsName: "Name",
        dnsValue: "Value",
        copy: "Copy",
        copied: "Copied",
        error: "Last Copy Error",
      },
      cutoverDialog: {
        title: (name: string) => `Move ${name} here?`,
        description:
          "Mailboxes are copied from the old server in the background. Incoming mail is held on this server during the last copy, so nothing is lost. Client settings stay the same.",
        submit: "Move Here",
      },
      rollbackDialog: {
        title: (name: string) => `Send ${name} back?`,
        description:
          "Logins and mail go to the old server again. Mail delivered here since the cutover stays here and is not copied back.",
        consequences: [
          "Logins are proxied to the old server again",
          "Mail delivered here since the cutover stays on this server",
        ],
        confirm: (name: string) => `Type ${name} to confirm`,
        submit: "Send Back",
      },
      removeDialog: {
        title: (name: string) => `Remove ${name}?`,
        description:
          "The domain is no longer tracked as a remote domain. The old server and the hosted domain are not touched.",
        consequences: ["Logins and mail relay for this domain stop"],
        confirm: (name: string) => `Type ${name} to confirm`,
        submit: "Remove",
      },
      progress: "Moving",
      toasts: {
        created: (name: string) => `${name} added.`,
        saved: (name: string) => `${name} saved.`,
        removed: (name: string) => `${name} removed.`,
        cutover: (name: string) => `Moving ${name} here.`,
        rolledBack: (name: string) => `${name} sent back.`,
      },
    },
  },
  tr: {
    tabs: { server: "Sunucu", migration: "Posta Taşıma" },
    description:
      "Müşterilerin postasını eski sunucudan bu sunucuya alan adı alan adı taşıyın; istemci ayarları değişmez.",
    states: {
      remote: "Eski Sunucuda",
      syncing: "Taşınıyor",
      final: "Taşınıyor (Son Kopya)",
      local: "Taşındı",
    },
    badge: {
      remote: "Eski Sunucuda",
      moving: "Taşınıyor...",
      local: "Taşındı",
      error: (message: string) => `Son kopya başarısız: ${message}`,
    },
    hosts: {
      title: "Posta Sunucusu Adları",
      description:
        "Posta sunucusunun geçerli sertifikayla yanıt verdiği ek adlar, örneğin mail.<eski sunucu>. DNS'i buraya taşınmadan önce her birine sertifika gerekir, yoksa posta programları uyarı verir.",
      add: "Ad Ekle",
      search: "Adlarda ara",
      empty: {
        title: "Ek ad yok",
        description:
          "DNS'i buraya yönlenince posta programları çalışmaya devam etsin diye eski sunucunun posta adını (mail.example.com gibi) ekleyin.",
      },
      columns: {
        name: "Ad",
        certificate: "Sertifika",
        expires: "Bitiş",
      },
      noCertificate: "Sertifika Yok",
      certSource: {
        dns01: "DNS-01",
        upload: "Yüklendi",
        import: "Eski Sunucudan Kopyalandı",
      },
      menu: (name: string) => `${name} için işlemler`,
      issue: "Sertifika Al (DNS-01)",
      upload: "Sertifika Yükle",
      importCert: "Eski Sunucudan Kopyala",
      remove: "Kaldır",
      create: {
        title: "Posta Sunucusu Adı Ekle",
        description:
          "Posta sunucusunun yanıt vermesi gereken ad, örneğin mail.eski-sunucu.com.",
        name: "Ad",
        submit: "Ad Ekle",
      },
      issueDialog: {
        title: (name: string) => `${name} İçin Sertifika Al`,
        description:
          "Let's Encrypt adı, DNS sağlayıcısı üzerinden oluşturulan bir DNS kaydıyla doğrular; ad henüz buraya yönlenmiş olmak zorunda değil.",
        provider: "DNS Sağlayıcısı",
        none: "Henüz kimlik bilgili DNS sağlayıcısı yok. Araçlar ve Ayarlar altından ekleyin.",
        submit: "Sertifika Al",
      },
      uploadDialog: {
        title: (name: string) => `${name} İçin Sertifika Yükle`,
        description:
          "Özel anahtarı ve sertifika zincirini (önce yaprak sertifika) PEM biçiminde yapıştırın.",
        key: "Özel Anahtar (PEM)",
        chain: "Sertifika Zinciri (PEM)",
        submit: "Yükle",
      },
      importDialog: {
        title: (name: string) => `${name} Sertifikasını Kopyala`,
        description:
          "Sertifika dosyalarını bir içe aktarma kaynağının SSH bağlantısı üzerinden eski sunucudan kopyalar.",
        source: "İçe Aktarma Kaynağı",
        none: "Henüz içe aktarma kaynağı yok. Eski sunucuyu Araçlar ve Ayarlar > İçe aktar altından bağlayın.",
        submit: "Sertifikayı Kopyala",
      },
      removeDialog: {
        title: (name: string) => `${name} kaldırılsın mı?`,
        description:
          "Posta sunucusu bu ada yanıt vermeyi bırakır ve sertifikası silinir.",
        submit: "Kaldır",
      },
      toasts: {
        created: (name: string) => `${name} eklendi.`,
        removed: (name: string) => `${name} kaldırıldı.`,
        issued: (name: string) => `${name} sertifikası alındı.`,
        uploaded: (name: string) => `${name} sertifikası yüklendi.`,
        imported: (name: string) => `${name} sertifikası kopyalandı.`,
      },
    },
    sources: {
      title: "Kaynak Posta Sunucuları",
      description:
        "Eski posta sunucuları. Girişler onlara yönlendirilir, giden posta onlar üzerinden iletilir, son kopya onlardan okunur. Kaynak, 25 numaralı portta bu sunucunun IP adresine güvenmeli ya da bir iletme girişi vermelisiniz.",
      add: "Kaynak Ekle",
      search: "Kaynaklarda ara",
      empty: {
        title: "Kaynak posta sunucusu yok",
        description:
          "Taşımak istediğiniz alan adlarını eklemeden önce eski sunucuyu (örneğin Plesk) ekleyin.",
      },
      columns: {
        name: "Ad",
        host: "Sunucu",
        sync: "Kopyalama Yöntemi",
        domains: "Alan Adları",
      },
      syncMethods: {
        imap: "IMAP (Ana Kullanıcı)",
        import: "İçe Aktarma Kaynağı (Dosya)",
        staged: "Önceden Kopyalanmış Maildir'ler (Hazırlanmış)",
      },
      domainCount: (n: number) => `${n} alan adı`,
      menu: (name: string) => `${name} için işlemler`,
      edit: "Düzenle",
      test: "Bağlantıyı Sına",
      remove: "Kaldır",
      testOk: (name: string) => `${name}: tüm kontroller geçti.`,
      testFailed: (name: string, detail: string) =>
        `${name}: ${detail || "bir kontrol başarısız"}`,
      testTitle: (name: string) => `${name} bağlantı testi`,
      services: {
        imap: "IMAP",
        pop3: "POP3",
        smtp: "SMTP",
        relay: "İletme",
      },
      form: {
        createTitle: "Kaynak Posta Sunucusu Ekle",
        editTitle: (name: string) => `${name} düzenle`,
        description:
          "Girişlerin yönlendirildiği, postanın iletildiği ve son kopyanın okunduğu sunucu.",
        name: "Ad",
        host: "Sunucu Adı veya IP Adresi",
        hostHint: "Eski sunucunun adresi, örneğin 192.0.2.10.",
        imapPort: "IMAP Portu",
        imapTls: "IMAP Güvenliği",
        pop3Port: "POP3 Portu",
        pop3Tls: "POP3 Güvenliği",
        smtpPort: "SMTP Portu",
        relayPort: "İletme Portu",
        relayTls: "İletme Güvenliği",
        relayUser: "İletme Girişi",
        relayUserHint:
          "İsteğe bağlı. Yoksa kaynak, 25 numaralı portta bu sunucunun IP adresine güvenmeli. Güvenlik Şifrele olmalı. Boş bırakırsanız kaldırılır.",
        relayPassword: "İletme Parolası",
        passwordKeep: "Kayıtlı parolayı korumak için boş bırakın.",
        verifyCert: "Kaynağın Sertifikasını Doğrula",
        verifyCertHint:
          "Varsayılan kapalı: eski sunucuların sertifikası çoğu zaman kendinden imzalıdır.",
        syncMethod: "Kopyalama Yöntemi",
        masterUser: "Ana Kullanıcı",
        masterUserHint:
          "Eski sunucudaki Dovecot ana kullanıcısı; son kopya için tüm posta kutularını okur. Boş bırakırsanız kaldırılır.",
        masterPassword: "Ana Kullanıcı Parolası",
        importSource: "İçe Aktarma Kaynağı",
        importSourceHint:
          "Posta klasörlerini kopyalayan SSH bağlantısı (Araçlar ve Ayarlar > İçe aktar).",
        noImportSource: "Yok",
        stagingDir: "Hazırlık Klasörü",
        stagingDirHint:
          "/var/lib/metrial/mail-staging altında, önceden kopyalanmış <alan adı>/<kullanıcı>/Maildir yapısını tutan klasör. Bir içe aktarma kaynağıyla taşıma, postası bekletilirken her alan adını rsync ile günceller.",
        stagingImportHint:
          "İsteğe bağlı: varsa taşıma her alan adını rsync ile günceller.",
        stored: "Parola kayıtlı",
        submit: "Kaynak Ekle",
        save: "Kaydet",
        duplicate: "Bu adda bir kaynak zaten var.",
        needsMaster: "IMAP yöntemi için ana kullanıcı ve parola gerekir.",
        needsImport:
          "İçe aktarma yöntemi için bir içe aktarma kaynağı gerekir.",
        needsEncrypt: "İletme girişi için iletme güvenliği Şifrele olmalı.",
        advanced: "Portlar ve Güvenlik",
      },
      tls: { tls: "TLS", starttls: "STARTTLS", none: "Yok" },
      relayTls: { encrypt: "Şifrele", may: "Sunulursa", none: "Yok" },
      removeDialog: {
        title: (name: string) => `${name} kaldırılsın mı?`,
        description:
          "Hâlâ alan adı olan bir kaynak kaldırılamaz. Önce o alan adlarını taşıyın veya kaldırın.",
        submit: "Kaldır",
      },
      toasts: {
        created: (name: string) => `${name} eklendi.`,
        saved: (name: string) => `${name} kaydedildi.`,
        removed: (name: string) => `${name} kaldırıldı.`,
      },
    },
    remote: {
      title: "Uzaktaki Alan Adları",
      description:
        "Postası hâlâ eski sunucuda olan alan adları. Taşımaya kadar girişler oraya yönlendirilir ve posta oraya iletilir; taşıma sırasında posta kutuları kopyalanır ve son kopya boyunca gelen posta burada tutulur.",
      add: "Alan Adı Ekle",
      search: "Alan adlarında ara",
      empty: {
        title: "Uzaktaki alan adı yok",
        description:
          "Postası hâlâ eski sunucuda olan bir alan adı ekleyin. Önce aboneliğini içe aktarın, sonra buraya taşıyın.",
        needSource: "Önce bir kaynak posta sunucusu ekleyin.",
      },
      columns: {
        name: "Alan Adı",
        source: "Kaynak",
        state: "Durum",
        mailboxes: "Posta Kutuları",
        lastSync: "Son Kopya",
      },
      menu: (name: string) => `${name} için işlemler`,
      open: "Ayrıntılar",
      changeSource: "Kaynağı Değiştir",
      cutover: "Buraya Taşı",
      rollback: "Geri Gönder",
      remove: "Kaldır",
      needsSubscription: "Önce aboneliği içe aktarın.",
      needsMailboxes: "Önce e-postayı açın ve posta kutuları oluşturun.",
      create: {
        title: "Uzaktaki Alan Adı Ekle",
        description: "Postası hâlâ eski sunucuda olan alan adı.",
        name: "Alan Adı",
        source: "Kaynak Posta Sunucusu",
        submit: "Alan Adı Ekle",
      },
      editSource: {
        title: (name: string) => `${name} Kaynağını Değiştir`,
        description: "Bu alan adının postasını tutan eski sunucuyu seçin.",
        submit: "Kaydet",
      },
      detail: {
        stateTitle: "Durum",
        state: "Durum",
        source: "Kaynak",
        mailboxes: "Posta Kutuları",
        lastSync: "Son Kopya",
        cutoverAt: "Taşınma Zamanı",
        never: "Hiç",
        report: "Posta Kutusu Kopya Raporu",
        reportOk: "Kopyalandı",
        reportFailed: "Başarısız",
        dnsTitle: "Değiştirilecek DNS Kayıtları",
        dnsDescription:
          "Posta doğrudan buraya gelsin diye bu kayıtları alan adının DNS sağlayıcısında değiştirin.",
        dnsName: "Ad",
        dnsValue: "Değer",
        copy: "Kopyala",
        copied: "Kopyalandı",
        error: "Son Kopya Hatası",
      },
      cutoverDialog: {
        title: (name: string) => `${name} buraya taşınsın mı?`,
        description:
          "Posta kutuları eski sunucudan arka planda kopyalanır. Son kopya sırasında gelen posta bu sunucuda tutulur, hiçbir şey kaybolmaz. İstemci ayarları aynı kalır.",
        submit: "Buraya Taşı",
      },
      rollbackDialog: {
        title: (name: string) => `${name} geri gönderilsin mi?`,
        description:
          "Girişler ve posta yeniden eski sunucuya gider. Taşımadan beri buraya gelen posta burada kalır, geri kopyalanmaz.",
        consequences: [
          "Girişler yeniden eski sunucuya yönlendirilir",
          "Taşımadan beri buraya gelen posta bu sunucuda kalır",
        ],
        confirm: (name: string) => `Onaylamak için ${name} yazın`,
        submit: "Geri Gönder",
      },
      removeDialog: {
        title: (name: string) => `${name} kaldırılsın mı?`,
        description:
          "Alan adı artık uzaktaki alan adı olarak izlenmez. Eski sunucuya ve barındırılan alan adına dokunulmaz.",
        consequences: ["Bu alan adının girişleri ve posta iletmesi durur"],
        confirm: (name: string) => `Onaylamak için ${name} yazın`,
        submit: "Kaldır",
      },
      progress: "Taşınıyor",
      toasts: {
        created: (name: string) => `${name} eklendi.`,
        saved: (name: string) => `${name} kaydedildi.`,
        removed: (name: string) => `${name} kaldırıldı.`,
        cutover: (name: string) => `${name} buraya taşınıyor.`,
        rolledBack: (name: string) => `${name} geri gönderildi.`,
      },
    },
  },
})
