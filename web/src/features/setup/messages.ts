import { defineMessages } from "@/i18n"

import type { StepKey, StepStatus } from "./types"

type StepText = { title: string; description: string }

export const setupMessages = defineMessages({
  en: {
    title: "Server Setup",
    description: "A few things this server needs before you host sites on it.",
    notNow: "Not Now",
    dismissed:
      "Setup postponed. Open it any time from Tools & Settings › Server Setup.",
    showAgain: "Show After Login Again",
    shownAgain: "Server setup will show after the next sign-in.",
    finishedOn: (date: string) => `Finished on ${date}.`,
    postponedNote: "Postponed: it no longer opens after sign-in.",
    stepsLabel: "Setup Steps",
    stepOf: (n: number, total: number) => `Step ${n} of ${total}`,
    back: "Back",
    next: "Next",
    skip: "Skip",
    save: "Save",
    optional: "Optional",
    status: {
      done: "Done",
      todo: "To Do",
      skipped: "Skipped",
      unavailable: "Not Available",
    } satisfies Record<StepStatus, string>,
    level: {
      ok: "OK",
      warn: "Warning",
      fail: "Failing",
      info: "Manual",
    },
    skippedNote: {
      lead: "You skipped this step.",
      text: "It stays open on the list; you can still do it here.",
      undo: "Undo Skip",
    },
    steps: {
      public_address: {
        title: "Public Address",
        description:
          "The IP address the internet reaches this server on. DNS records of every site point here.",
      },
      panel_address: {
        title: "Panel Address",
        description:
          "A host name for this panel with a Let's Encrypt certificate.",
      },
      mail_host: {
        title: "Mail Server Name",
        description:
          "The name this server greets other mail servers with. It needs matching DNS and reverse DNS.",
      },
      acme_email: {
        title: "Let's Encrypt Contact",
        description:
          "Let's Encrypt writes here before a certificate expires or when something about it changes.",
      },
      defaults: {
        title: "First Plan",
        description:
          "Customers' subscriptions are on a plan: the limits for disk, traffic, domains, databases and mailboxes.",
      },
      customer: {
        title: "First Customer",
        description:
          "Add a customer and their first subscription now, or later from Customers.",
      },
    } satisfies Record<StepKey, StepText>,
    summary: {
      title: "Summary",
      description:
        "Where each step stands and what the server's diagnostics say.",
      steps: "Steps",
      diagnostics: "Diagnostics",
      diagnosticsDescription:
        "The same checks as Tools & Settings › Diagnostics.",
      rerun: "Run Again",
      finish: "Finish Setup",
      finished: "Server setup finished.",
      open: "Open",
      remaining: (n: number) =>
        n === 1
          ? "1 step is still open. You can finish anyway and come back later."
          : `${n} steps are still open. You can finish anyway and come back later.`,
      allDone: "Every step is done.",
    },
    public: {
      checkTitle: "Public Address",
      ok: (ip: string) => `Known: ${ip}`,
      okDetected: (ip: string) =>
        `Detected on an interface: ${ip}. Save it to confirm.`,
      private: (ip: string) =>
        `${ip} is a private address: the server is behind NAT.`,
      privateHint:
        "Customers' DNS records need the public address of the router or firewall in front of it.",
      unknown: "No public address is known.",
      unknownHint:
        "The server only has private addresses. Enter the public one, or detect it via the internet.",
      ipv4: "Public IPv4",
      ipv6: "Public IPv6",
      ipv4Placeholder: "e.g. 203.0.113.10",
      ipv6Placeholder: "e.g. 2001:db8::10",
      fieldHint: "Leave empty to clear the saved address.",
      natNote:
        "A private address is fine behind NAT, but sites will then only work where that address is reachable.",
      saved: "Public address saved",
      interfaces: "Addresses on This Server",
      interfacesDescription:
        "Read from the network interfaces; nothing is sent out.",
      noInterfaces: "No interface addresses found.",
      showAll: (n: number) => `Show all ${n}`,
      showFewer: "Show Fewer",
      scope: {
        public: "Public",
        private: "Private",
        tailscale: "Tailscale",
        loopback: "Loopback",
        link_local: "Link-Local",
      },
      detect: {
        lead: "Behind NAT?",
        text: "Ask an IP echo service which address your traffic comes from.",
        button: "Detect via Internet",
        endpoint: (url: string) => `Asks ${url}`,
        found: "Detected. Check the fields and save.",
        none: "No address detected",
      },
    },
    panel: {
      current: "Current Address",
      host: "Host Name",
      url: "Panel URL",
      https: "HTTPS",
      certificate: "Certificate",
      issuer: "Issuer",
      expires: "Expires",
      notSet: "Not Set",
      httpsOn: "On",
      httpsOff: "Off",
      none: "None",
      managedOff:
        "The panel's web server config isn't managed by metrial yet; saving a host name takes it over.",
      checks: "Checks",
      dnsTitle: (name: string) => `DNS for ${name}`,
      httpsTitle: "Certificate",
      httpsOk: (date: string) => `Valid until ${date}`,
      httpsMissing: "No certificate: the panel answers on plain http.",
      noHost: "No host name yet: the panel is only reachable by IP address.",
      newHost: "Host Name",
      newHostPlaceholder: "panel.example.com",
      newHostHint:
        "The name must already point to this server: Let's Encrypt checks it before issuing.",
      httpOnly: "HTTP only, no certificate",
      httpOnlyHint:
        "Not recommended: passwords travel unencrypted. Use it only on a private network.",
      submit: "Move Panel and Get Certificate",
      submitHttp: "Move Panel (HTTP)",
      moving: "Asking Let's Encrypt… this can take a minute.",
      failed: "The panel was not moved.",
      movedLead: (url: string) => `Panel moved to ${url}.`,
      movedText: "You'll sign in again there. Redirecting…",
      go: "Go to the New Address",
      dbUi: {
        title: "phpMyAdmin and pgweb Address",
        intro:
          "By default phpMyAdmin and pgweb answer on the panel's own address. Giving them a host name of their own keeps a flaw in either tool away from the panel's session.",
        host: "Host Name",
        sameOrigin: "The panel's own address",
        certificate: "Certificate",
        dnsTitle: (name: string) => `DNS for ${name}`,
        certOk: (date: string) => `Valid until ${date}`,
        certMissing: "No certificate: sign-in links travel over plain http.",
        newHost: "Host Name for phpMyAdmin and pgweb",
        newHostPlaceholder: "db.example.com",
        newHostHint:
          "A name of its own, pointing to this server. The panel's address then answers 404 for both tools.",
        submit: "Move the Tools and Get Certificate",
        submitHttp: "Move the Tools (HTTP)",
        remove: "Back to the Panel's Address",
        working: "Asking Let's Encrypt… this can take a minute.",
        failed: "The database tools were not moved.",
        movedLead: (url: string) => `phpMyAdmin and pgweb now open on ${url}.`,
        removedLead:
          "phpMyAdmin and pgweb answer on the panel's address again.",
      },
    },
    dns: {
      points_here: (ips: string) => `Points to this server (${ips}).`,
      elsewhere: (ips: string) =>
        `Points to ${ips}, not to this server. Change its A/AAAA record at your DNS provider.`,
      missing:
        "Doesn't resolve. Add an A record (and AAAA for IPv6) pointing to this server's public address.",
      unknown: (ips: string) =>
        `Resolves to ${ips}, but this server's public address is unknown, so it can't be compared.`,
    },
    mail: {
      notInstalledLead: "Mail isn't installed on this server.",
      notInstalledText:
        "This step is for servers with the mail stack. To add it, run the installer again on the server with --mail.",
      name: "Mail Server Name",
      namePlaceholder: "mail.example.com",
      nameHint:
        "Usually the panel's host name. It must be a fully qualified name that resolves to this server.",
      saved: "Mail server name saved",
      checks: "Checks",
      forward: "Forward DNS",
      ptr: "Reverse DNS (PTR)",
      cert: "Certificate",
      certOk: "The panel certificate covers this name: SMTP and IMAP use it.",
      certMissing:
        "The panel certificate doesn't cover this name. Use the panel host name, or set the panel address first.",
      hostSpf: "SPF of the Mail Name",
      hostDkim: "DKIM of the Mail Name",
      hostRecordOk: (name: string) => `${name} is published.`,
      hostRecordMissing:
        "PHP mail() of sites without mail here, cron output and bounces leave as <user>@ this name: publish this record so Gmail and others accept them.",
      inbound: "Inbound Ports",
      inboundText:
        "Ports 25, 465, 587 and 993 must be open in any firewall in front of this server (provider or cloud firewall, router). This can't be tested from inside.",
      outbound: "Outbound Port 25",
      outboundText:
        "Many providers block outgoing mail on port 25 until you ask them to open it.",
      outboundButton: "Test Outbound Port 25",
      outboundOk: (target: string) => `Reachable: ${target} answered.`,
      outboundFail: (target: string, error: string) =>
        `Blocked: ${target} — ${error}`,
      outboundError: {
        blocked: "no answer within 8 s (port 25 is probably blocked)",
        no_greeting: "connected, but no greeting within 8 s",
        bad_greeting: "the server answered with an unexpected greeting",
        connect_failed: (error: string) => `the connection failed (${error})`,
      },
      ptrState: {
        match: (ip: string, names: string) => `${ip} → ${names}. Matches.`,
        mismatch: (ip: string, names: string) =>
          `${ip} → ${names}, not the mail name.`,
        missing: (ip: string) => `${ip} has no reverse DNS record.`,
        private_ip: (ip: string) =>
          `${ip} is private: reverse DNS is set where the public address lives, so it can't be checked from here.`,
        no_address: () => "Save the public address first.",
        no_name: () => "Save a mail server name first.",
      },
      ptrHowTo: (ip: string, name: string) =>
        `Set the reverse DNS of ${ip} to ${name} at your hosting provider (or ISP, for a home connection). Look for "Reverse DNS", "rDNS" or "PTR" in their panel. It is one setting per server IP, not per customer. Many mail servers reject mail without it.`,
    },
    acme: {
      email: "Contact Email",
      placeholder: "admin@example.com",
      hint: "Use an address you read; Let's Encrypt only writes about your certificates.",
      ok: (email: string) => `Saved: ${email}`,
      env: (email: string) =>
        `${email}, from the server environment. Save it to keep it in the panel.`,
      unset:
        "Not set. Certificates still work, but you won't hear about problems before they expire.",
      saved: "Let's Encrypt contact saved",
    },
    defaults: {
      existing: (n: number) =>
        n === 1 ? "1 plan exists." : `${n} plans exist.`,
      openPlans: "Open Plans",
      none: "No plans yet: subscriptions can't be created without one.",
      values: "Built-In Defaults",
      name: "Plan Name",
      disk: "Disk",
      traffic: "Traffic per Month",
      domains: "Domains",
      databases: "Databases",
      mailboxes: "Mailboxes",
      php: "PHP",
      phpNewest: "Newest Installed",
      shell: "Shell Access",
      create: "Create Plan",
      customize: "Customize…",
      created: (name: string) => `Plan ${name} created`,
    },
    customer: {
      existing: (customers: number, subscriptions: number) =>
        `${customers} ${customers === 1 ? "customer" : "customers"}, ${subscriptions} ${subscriptions === 1 ? "subscription" : "subscriptions"}.`,
      none: "No customers yet.",
      addCustomer: "Add Customer",
      addSubscription: "Add Subscription",
      needPlan: "Create a plan first: a subscription needs one.",
      openCustomers: "Open Customers",
    },
    hub: "Server Setup",
  },
  tr: {
    title: "Sunucu Kurulumu",
    description:
      "Bu sunucuda site barındırmadan önce ayarlanması gereken birkaç şey.",
    notNow: "Şimdi Değil",
    dismissed:
      "Kurulum ertelendi. Araçlar ve Ayarlar › Sunucu Kurulumu'ndan istediğin zaman açabilirsin.",
    showAgain: "Girişten Sonra Yine Göster",
    shownAgain: "Sunucu kurulumu bir sonraki girişte gösterilecek.",
    finishedOn: (date: string) => `${date} tarihinde tamamlandı.`,
    postponedNote: "Ertelendi: girişten sonra artık açılmıyor.",
    stepsLabel: "Kurulum Adımları",
    stepOf: (n: number, total: number) => `Adım ${n} / ${total}`,
    back: "Geri",
    next: "İleri",
    skip: "Atla",
    save: "Kaydet",
    optional: "İsteğe Bağlı",
    status: {
      done: "Tamam",
      todo: "Yapılacak",
      skipped: "Atlandı",
      unavailable: "Kullanılamıyor",
    },
    level: {
      ok: "Tamam",
      warn: "Uyarı",
      fail: "Sorunlu",
      info: "Elle",
    },
    skippedNote: {
      lead: "Bu adımı atladın.",
      text: "Listede açık kalır; yine de burada yapabilirsin.",
      undo: "Atlamayı Geri Al",
    },
    steps: {
      public_address: {
        title: "Genel Adres",
        description:
          "İnternetin bu sunucuya ulaştığı IP adresi. Tüm sitelerin DNS kayıtları buraya yönlenir.",
      },
      panel_address: {
        title: "Panel Adresi",
        description: "Bu panel için Let's Encrypt sertifikalı bir alan adı.",
      },
      mail_host: {
        title: "Posta Sunucusu Adı",
        description:
          "Bu sunucunun diğer posta sunucularına kendini tanıttığı ad. Uyumlu DNS ve ters DNS gerekir.",
      },
      acme_email: {
        title: "Let's Encrypt İletişim Adresi",
        description:
          "Let's Encrypt bir sertifikanın süresi dolmadan önce ya da bir değişiklik olduğunda buraya yazar.",
      },
      defaults: {
        title: "İlk Paket",
        description:
          "Müşteri abonelikleri bir pakete bağlıdır: disk, trafik, alan adı, veritabanı ve posta kutusu sınırları.",
      },
      customer: {
        title: "İlk Müşteri",
        description:
          "Bir müşteri ve ilk aboneliğini şimdi ekle ya da daha sonra Müşteriler'den.",
      },
    },
    summary: {
      title: "Özet",
      description: "Her adımın durumu ve sunucu tanılamasının sonuçları.",
      steps: "Adımlar",
      diagnostics: "Tanılama",
      diagnosticsDescription:
        "Araçlar ve Ayarlar › Tanılama ile aynı kontroller.",
      rerun: "Yeniden Çalıştır",
      finish: "Kurulumu Tamamla",
      finished: "Sunucu kurulumu tamamlandı.",
      open: "Aç",
      remaining: (n: number) =>
        `${n} adım hâlâ açık. Yine de tamamlayıp daha sonra dönebilirsin.`,
      allDone: "Tüm adımlar tamam.",
    },
    public: {
      checkTitle: "Genel Adres",
      ok: (ip: string) => `Biliniyor: ${ip}`,
      okDetected: (ip: string) =>
        `Bir ağ arayüzünde bulundu: ${ip}. Onaylamak için kaydet.`,
      private: (ip: string) => `${ip} özel bir adres: sunucu NAT arkasında.`,
      privateHint:
        "Müşterilerin DNS kayıtları, önündeki modem ya da güvenlik duvarının genel adresine ihtiyaç duyar.",
      unknown: "Bilinen bir genel adres yok.",
      unknownHint:
        "Sunucunun yalnızca özel adresleri var. Genel adresi gir ya da internet üzerinden algıla.",
      ipv4: "Genel IPv4",
      ipv6: "Genel IPv6",
      ipv4Placeholder: "ör. 203.0.113.10",
      ipv6Placeholder: "ör. 2001:db8::10",
      fieldHint: "Kayıtlı adresi silmek için boş bırak.",
      natNote:
        "NAT arkasında özel adres kullanılabilir, ama siteler yalnızca bu adrese ulaşılabilen yerlerde çalışır.",
      saved: "Genel adres kaydedildi",
      interfaces: "Bu Sunucudaki Adresler",
      interfacesDescription:
        "Ağ arayüzlerinden okunur; dışarıya hiçbir şey gönderilmez.",
      noInterfaces: "Arayüz adresi bulunamadı.",
      showAll: (n: number) => `${n} adresin tümünü göster`,
      showFewer: "Daha Az Göster",
      scope: {
        public: "Genel",
        private: "Özel",
        tailscale: "Tailscale",
        loopback: "Loopback",
        link_local: "Link-local",
      },
      detect: {
        lead: "NAT arkasında mı?",
        text: "Trafiğinin hangi adresten çıktığını bir IP yankı servisine sor.",
        button: "İnternet Üzerinden Algıla",
        endpoint: (url: string) => `${url} adresine sorar`,
        found: "Algılandı. Alanları kontrol edip kaydet.",
        none: "Adres algılanamadı",
      },
    },
    panel: {
      current: "Geçerli Adres",
      host: "Alan Adı",
      url: "Panel URL'si",
      https: "HTTPS",
      certificate: "Sertifika",
      issuer: "Sağlayıcı",
      expires: "Bitiş",
      notSet: "Ayarlanmamış",
      httpsOn: "Açık",
      httpsOff: "Kapalı",
      none: "Yok",
      managedOff:
        "Panelin web sunucusu ayarı henüz metrial tarafından yönetilmiyor; bir alan adı kaydetmek yönetimi devralır.",
      checks: "Kontroller",
      dnsTitle: (name: string) => `${name} için DNS`,
      httpsTitle: "Sertifika",
      httpsOk: (date: string) => `${date} tarihine kadar geçerli`,
      httpsMissing: "Sertifika yok: panel düz http üzerinden yanıt veriyor.",
      noHost: "Henüz alan adı yok: panele yalnızca IP adresiyle ulaşılıyor.",
      newHost: "Alan Adı",
      newHostPlaceholder: "panel.example.com",
      newHostHint:
        "Ad şimdiden bu sunucuya yönlenmeli: Let's Encrypt sertifika vermeden önce kontrol eder.",
      httpOnly: "Yalnızca HTTP, sertifikasız",
      httpOnlyHint:
        "Önerilmez: parolalar şifrelenmeden gider. Yalnızca özel ağda kullan.",
      submit: "Paneli Taşı ve Sertifika Al",
      submitHttp: "Paneli Taşı (HTTP)",
      moving: "Let's Encrypt'e soruluyor… bir dakika sürebilir.",
      failed: "Panel taşınmadı.",
      movedLead: (url: string) => `Panel ${url} adresine taşındı.`,
      movedText: "Orada yeniden giriş yapacaksın. Yönlendiriliyor…",
      go: "Yeni Adrese Git",
      dbUi: {
        title: "phpMyAdmin ve pgweb Adresi",
        intro:
          "Varsayılan olarak phpMyAdmin ve pgweb panelin kendi adresinde yanıt verir. Onlara ayrı bir alan adı vermek, iki araçtan birindeki bir açığın panelin oturumuna ulaşmasını engeller.",
        host: "Alan Adı",
        sameOrigin: "Panelin kendi adresi",
        certificate: "Sertifika",
        dnsTitle: (name: string) => `${name} için DNS`,
        certOk: (date: string) => `${date} tarihine kadar geçerli`,
        certMissing:
          "Sertifika yok: giriş bağlantıları düz http üzerinden gider.",
        newHost: "phpMyAdmin ve pgweb İçin Alan Adı",
        newHostPlaceholder: "db.example.com",
        newHostHint:
          "Kendine ait, bu sunucuya yönlenen bir ad. Panelin adresi bu iki araç için 404 döner.",
        submit: "Araçları Taşı ve Sertifika Al",
        submitHttp: "Araçları Taşı (HTTP)",
        remove: "Panelin Adresine Geri Dön",
        working: "Let's Encrypt'e soruluyor… bir dakika sürebilir.",
        failed: "Veritabanı araçları taşınmadı.",
        movedLead: (url: string) =>
          `phpMyAdmin ve pgweb artık ${url} adresinde açılıyor.`,
        removedLead:
          "phpMyAdmin ve pgweb yeniden panelin adresinde yanıt veriyor.",
      },
    },
    dns: {
      points_here: (ips: string) => `Bu sunucuya yönleniyor (${ips}).`,
      elsewhere: (ips: string) =>
        `Bu sunucuya değil, ${ips} adresine yönleniyor. DNS sağlayıcında A/AAAA kaydını değiştir.`,
      missing:
        "Çözümlenmiyor. Bu sunucunun genel adresine yönlenen bir A kaydı (IPv6 için AAAA) ekle.",
      unknown: (ips: string) =>
        `${ips} adresine çözümleniyor, ama bu sunucunun genel adresi bilinmediği için karşılaştırılamıyor.`,
    },
    mail: {
      notInstalledLead: "Bu sunucuda posta kurulu değil.",
      notInstalledText:
        "Bu adım posta altyapısı olan sunucular için. Eklemek için sunucuda kurulum betiğini --mail ile yeniden çalıştır.",
      name: "Posta Sunucusu Adı",
      namePlaceholder: "mail.example.com",
      nameHint:
        "Genellikle panelin alan adı. Bu sunucuya çözümlenen tam bir alan adı olmalı.",
      saved: "Posta sunucusu adı kaydedildi",
      checks: "Kontroller",
      forward: "İleri DNS",
      ptr: "Ters DNS (PTR)",
      cert: "Sertifika",
      certOk: "Panel sertifikası bu adı kapsıyor: SMTP ve IMAP bunu kullanır.",
      certMissing:
        "Panel sertifikası bu adı kapsamıyor. Panelin alan adını kullan ya da önce panel adresini ayarla.",
      hostSpf: "Posta Sunucusu Adının SPF Kaydı",
      hostDkim: "Posta Sunucusu Adının DKIM Kaydı",
      hostRecordOk: (name: string) => `${name} yayında.`,
      hostRecordMissing:
        "Postası burada olmayan sitelerin PHP mail() iletileri, cron çıktısı ve geri dönen postalar <kullanıcı>@ bu ad olarak gider: Gmail ve diğerlerinin kabul etmesi için bu kaydı yayınla.",
      inbound: "Gelen Portlar",
      inboundText:
        "25, 465, 587 ve 993 numaralı portlar sunucunun önündeki her güvenlik duvarında (sağlayıcı ya da bulut güvenlik duvarı, modem) açık olmalı. Bu, sunucunun içinden test edilemez.",
      outbound: "Giden 25 Numaralı Port",
      outboundText:
        "Birçok sağlayıcı, sen açılmasını isteyene kadar 25 numaralı porttan giden postayı engeller.",
      outboundButton: "Giden 25 Numaralı Portu Test Et",
      outboundOk: (target: string) => `Erişilebilir: ${target} yanıt verdi.`,
      outboundFail: (target: string, error: string) =>
        `Engelli: ${target} — ${error}`,
      outboundError: {
        blocked: "8 sn içinde yanıt yok (25 portu büyük olasılıkla engelli)",
        no_greeting: "bağlandı ama 8 sn içinde karşılama gelmedi",
        bad_greeting: "sunucu beklenmeyen bir karşılama gönderdi",
        connect_failed: (error: string) => `bağlantı kurulamadı (${error})`,
      },
      ptrState: {
        match: (ip: string, names: string) => `${ip} → ${names}. Uyuşuyor.`,
        mismatch: (ip: string, names: string) =>
          `${ip} → ${names}, posta adı değil.`,
        missing: (ip: string) => `${ip} için ters DNS kaydı yok.`,
        private_ip: (ip: string) =>
          `${ip} özel bir adres: ters DNS genel adresin bulunduğu yerde ayarlanır, buradan kontrol edilemez.`,
        no_address: () => "Önce genel adresi kaydet.",
        no_name: () => "Önce bir posta sunucusu adı kaydet.",
      },
      ptrHowTo: (ip: string, name: string) =>
        `${ip} adresinin ters DNS kaydını hosting sağlayıcında (ev bağlantısında internet sağlayıcında) ${name} olarak ayarla. Panellerinde "Reverse DNS", "rDNS" ya da "PTR" olarak geçer. Müşteri başına değil, sunucu IP'si başına tek bir ayardır. Birçok posta sunucusu bu kayıt olmadan postayı reddeder.`,
    },
    acme: {
      email: "İletişim E-postası",
      placeholder: "admin@example.com",
      hint: "Okuduğun bir adres kullan; Let's Encrypt yalnızca sertifikaların hakkında yazar.",
      ok: (email: string) => `Kayıtlı: ${email}`,
      env: (email: string) =>
        `${email}, sunucu ortamından. Panelde tutmak için kaydet.`,
      unset:
        "Ayarlanmamış. Sertifikalar yine çalışır, ama süreleri dolmadan sorunlardan haberin olmaz.",
      saved: "Let's Encrypt iletişim adresi kaydedildi",
    },
    defaults: {
      existing: (n: number) => `${n} paket var.`,
      openPlans: "Paketleri Aç",
      none: "Henüz paket yok: paket olmadan abonelik oluşturulamaz.",
      values: "Hazır Varsayılanlar",
      name: "Paket Adı",
      disk: "Disk",
      traffic: "Aylık Trafik",
      domains: "Alan Adı",
      databases: "Veritabanı",
      mailboxes: "Posta Kutusu",
      php: "PHP",
      phpNewest: "Kurulu En Yeni Sürüm",
      shell: "Kabuk Erişimi",
      create: "Paket Oluştur",
      customize: "Özelleştir…",
      created: (name: string) => `${name} paketi oluşturuldu`,
    },
    customer: {
      existing: (customers: number, subscriptions: number) =>
        `${customers} müşteri, ${subscriptions} abonelik.`,
      none: "Henüz müşteri yok.",
      addCustomer: "Müşteri Ekle",
      addSubscription: "Abonelik Ekle",
      needPlan: "Önce bir paket oluştur: aboneliğin bir pakete ihtiyacı var.",
      openCustomers: "Müşterileri Aç",
    },
    hub: "Sunucu Kurulumu",
  },
})
