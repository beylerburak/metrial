import { defineRecordMessages } from "@/i18n"

export const domainsMessages = defineRecordMessages((w) => ({
  en: {
    tabs: { overview: "Overview", domains: "Domains" },
    title: "Domains",
    description: `Every domain gets its own web server config and runtime, and shares this ${w.project}'s PHP and system user.`,
    add: "Add Domain",
    usage: (used: number, max: number) =>
      max > 0
        ? `${used} of ${max} domains used`
        : `${used} ${used === 1 ? "domain" : "domains"} used · unlimited`,
    limitReached: "The plan's domain limit is reached.",
    columns: {
      domain: "Domain",
      kind: "Type",
      target: "Document Root / Target",
      dns: "DNS",
      ssl: "SSL",
      runtime: "Runtime",
      actions: "Actions",
    },
    list: {
      search: "Search domains",
      empty: "No domains yet",
      emptyHint: `Add a domain, subdomain, alias or redirect to this ${w.project}.`,
      noRuntime: "—",
      noDomain: "No Domain Yet",
      sslFilter: {
        none: "No SSL",
        valid: "Valid",
        soon: "Expiring Soon",
        expired: "Expired",
        failed: "Renewal Failed",
        selfsigned: "Temporary",
        cloudflare: "Behind Cloudflare",
      },
    },
    kinds: {
      main: "Main",
      domain: "Domain",
      subdomain: "Subdomain",
      alias: "Alias",
      redirect: "Redirect",
    },
    privateDns: {
      provider: "DNS provider",
      description:
        "Create DNS-only records pointing to the server’s Tailscale addresses.",
      choose: "Choose a DNS provider",
      noProvider:
        "Configure a Cloudflare DNS provider to create address records here.",
      create: "Create DNS Records",
      replaceTitle: "Replace conflicting DNS records?",
      replaceDescription:
        "Confirm to remove the conflicting records and create the DNS-only records shown below.",
      existing: "Conflicting records",
      desired: "Desired records",
      replace: "Replace Records",
      proxied: "proxied",
      applied: "DNS records are set.",
      incomplete: (type: string, name: string, value: string) =>
        `The provider did not confirm the change to ${type} ${name} → ${value}. Check the provider before trying again.`,
      created: (count: number) => `Records created: ${count}`,
      removed: (count: number) => `Records removed: ${count}`,
    },
    tailscale: {
      title: "Tailscale",
      network: "Network",
      server: "Server",
      addresses: "Addresses",
      unknown: "Unknown",
      loading: "Checking connection…",
      states: {
        connected: "Connected",
        signed_out: "Signed out. Run tailscale up on the server and sign in.",
        disconnected:
          "Disconnected. Run tailscale up on the server to connect.",
        not_installed:
          "Tailscale is not installed. Install it on the server, then run tailscale up.",
        unavailable:
          "Connection unavailable. Check that tailscaled is running on the server.",
      },
      access:
        "Devices allowed to reach this server can open private domains. Limit people or devices in Tailscale’s access controls.",
    },
    privacy: {
      title: "Access",
      description: "Who can open this domain.",
      badge: "Private",
      toggle: "Private (Tailscale Only)",
      hint: "Served only over this server's Tailscale network. From the internet the server does not know the name.",
      noHttp3: "Private domains have no HTTP/3.",
      madePrivate: "The domain is private now",
      madePublic: "The domain is public now",
      publishTitle: "Make the Domain Public",
      publishDescription: (name: string) =>
        `Anyone on the internet will be able to open ${name}. Domains that serve the same files become public with it.`,
      publishSubmit: "Make Public",
      dnsLead: "Private domain.",
      dnsNote:
        "Point the name at the server's Tailscale address, shown below. A publicly trusted certificate puts the name into public certificate logs, so the name itself should say nothing.",
      noAddress:
        "This server has no Tailscale address yet, so the private domain is not served.",
      certificateLead: "Private domain.",
      certificateNote:
        "Let's Encrypt cannot reach it over HTTP: use DNS-01 through a DNS provider, or a wildcard certificate. The certificate puts the name into public certificate logs.",
    },
    dns: {
      ok: "DNS OK",
      partial: "Partly Set",
      mismatch: "Points Elsewhere",
      missing: "Not Set",
      unconfigured: "Not Checked",
      cloudflare: "Behind Cloudflare",
      cloudflareNote:
        "Cloudflare proxies this domain; visitors reach the server through Cloudflare.",
      checking: "Checking",
      title: "DNS Records",
      description:
        "Set these records at the domain's DNS provider. The check resolves the names now.",
      name: "Name",
      type: "Type",
      value: "Value",
      found: "Resolves To",
      status: "Status",
      recheck: "Check Again",
      nothingFound: "Not Resolving",
      noPublicIp:
        "The server's public address is not configured (METRIAL_PUBLIC_IPV4 / METRIAL_PUBLIC_IPV6), so records cannot be compared.",
      resolvesTo: "Resolves To",
    },
    ssl: {
      behindCloudflare: "Behind Cloudflare",
      cloudflareLead: "Behind Cloudflare.",
      cloudflareNote:
        "Let's Encrypt reaches this server through Cloudflare. Before each order the panel fetches a test file through the domain, the way Let's Encrypt does.",
      probe: "Test Reachability",
      probeOk: "Let's Encrypt can reach this server.",
      probeOkNote: (names: string) => `Test file served through ${names}.`,
      probeFailed: "Let's Encrypt cannot reach this server.",
      probeAt: (name: string, status: string) => `${name}: ${status}`,
      probeHints: {
        unreachable:
          "The name could not be reached over HTTP (port 80). Check the DNS record and the firewall.",
        cloudflare_challenge:
          "Cloudflare answered with a security challenge (WAF, Bot Fight Mode or Under Attack Mode). Skip security for /.well-known/acme-challenge/ with a WAF custom rule.",
        cloudflare_origin_tls:
          "Cloudflare redirected to HTTPS (Always Use HTTPS or a redirect rule) and rejected this server's temporary certificate (SSL mode Full (strict)). Turn off Always Use HTTPS for /.well-known/acme-challenge/* with a Configuration Rule, or set SSL to Full until the certificate is issued.",
        cloudflare_origin_down:
          "Cloudflare could not reach this server (520-524). Check that the record in Cloudflare points to this server and that ports 80 and 443 are open.",
        redirect_rule:
          "A redirect sends /.well-known/acme-challenge/ to another host. Exclude this path from Cloudflare redirect rules and Page Rules.",
        always_https:
          "The request was redirected to HTTPS and the file did not come back. Turn off Always Use HTTPS for /.well-known/acme-challenge/* (Configuration Rule) or remove the redirect.",
        other_origin:
          "This server serves the file, but the public request for this name was answered by another server. Point the name's A/AAAA record (in Cloudflare: the proxied record) to this server.",
        other_server:
          "The file did not come back: another server answers this name (check the A/AAAA record in Cloudflare), or a cache rule rewrites the path.",
      },
      none: "No SSL",
      expires: (date: string) => `Until ${date}`,
      expired: "Expired",
      title: "SSL/TLS",
      description: "Certificate and HTTPS settings of this domain.",
      current: "Certificate",
      issuer: "Issuer",
      source: {
        letsencrypt: "Let's Encrypt",
        custom: "Custom",
        selfsigned: "Temporary, self-signed",
      },
      selfSignedBadge: "Temporary, self-signed",
      selfSignedLead: "Temporary, self-signed certificate.",
      selfSignedNote:
        "Browsers warn once. Let's Encrypt replaces it automatically within an hour of the domain pointing to this server.",
      selfSignedTitle: "Temporary Certificate",
      selfSignedHint:
        "HTTPS for testing before the DNS points here (e.g. through the hosts file after an import). Self-signed: browsers warn. Replaced by Let's Encrypt automatically.",
      selfSignedIssue: "Use a Temporary Certificate",
      selfSignedRenew: "Make a New One",
      selfSignedDone: "Temporary certificate installed",
      names: "Names",
      expiresAt: "Expires",
      lastError: "Last Renewal Error",
      noCertificate: "No certificate yet. The domain is served over HTTP only.",
      letsEncrypt: "Let's Encrypt",
      letsEncryptHint:
        "Free certificate, renewed automatically. The domain must already point to this server; www.<domain> is included when it is served and resolves.",
      challenge: "Validation Method",
      challengeHttp: "HTTP-01 (the site must be reachable on port 80)",
      challengeDns: "DNS-01 (Through a DNS Provider)",
      challengeHint:
        "DNS-01 also works for sites that are not reachable from the internet (private network, allowlist, proxy). The panel publishes the TXT records through the DNS provider; it is remembered and used for automatic renewals.",
      challengeIs: (provider: string | null) =>
        provider
          ? `Validation: DNS-01 through ${provider}`
          : "Validation: DNS-01",
      challengeProvider: "DNS Provider for DNS-01",
      challengeNoProvider: "Choose a DNS Provider",
      issue: "Get Certificate",
      reissue: "Renew Now",
      issued: "Certificate installed",
      issueFailed: "Couldn't get a certificate",
      wildcard: "Wildcard",
      wildcardTitle: "Wildcard Certificate",
      wildcardHint:
        "One certificate for *.domain and the domain itself (DNS-01). Renews automatically only with a DNS provider.",
      provider: "DNS Provider",
      providerManual: "Manual (Add the TXT Record Yourself)",
      providerHint:
        "Used and remembered for this domain. Providers are managed under DNS providers.",
      providerIs: (name: string) => `DNS provider: ${name}`,
      wildcardIssue: "Get Wildcard Certificate",
      wildcardReissue: "Renew Wildcard Certificate",
      wildcardIssued: "Wildcard certificate installed",
      wildcardPending: "Add the TXT record, then verify",
      txtIntro:
        "Add these TXT records at your DNS provider, wait a moment, then verify.",
      txtName: "Name",
      txtValue: "Value",
      copy: "Copy",
      copied: "Copied",
      verify: "Verify and Issue",
      upload: "Upload Certificate",
      uploadHint:
        "PEM private key and certificate chain (leaf first) covering the domain and www when served.",
      privateKey: "Private Key",
      chain: "Certificate Chain",
      uploadSubmit: "Install Certificate",
      uploaded: "Certificate installed",
      hostnames: {
        title: "Hostnames",
        description: "Names this site answers to.",
        www: (name: string) => `Serve www.${name}`,
        wwwHint:
          "www needs its own DNS record pointing here. Certificates include it only when it resolves.",
        extra: "Extra Host Names",
        extraHint:
          "One per line, at most 20. The site also answers on these names and the app receives the original Host header. Each needs a DNS record pointing here; order the certificate again afterwards (only names that resolve are included, the others are served over HTTP until then).",
        extraSave: "Save Host Names",
      },
      accessLog: {
        title: "Access Log",
        description: "What the site's nginx access log records.",
        label: "Request URLs in the Log",
        full: "Full URL (With Query String)",
        strip: "Path Only (No Query String)",
        off: "No Access Log",
        hint: "Query strings can hold tokens, email addresses and reset codes. Path only keeps them out of the log; traffic statistics still work.",
        offHint:
          "Nothing is logged for this site, so its traffic statistics and the access log viewer stay empty.",
      },
      settings: "HTTPS Settings",
      settingsHint: "Applied once a certificate is installed.",
      forceHttps: "Redirect HTTP to HTTPS",
      hsts: "HSTS",
      hstsHint: "Browsers only use HTTPS for a year. Turn on when HTTPS works.",
      http3: "HTTP/3",
      autoRenew: "Auto-Renew",
      saved: "Settings saved",
      remove: "Remove Certificate",
      removed: "Certificate removed",
      removeDialog: {
        title: "Remove Certificate",
        description: "The domain is served over HTTP only afterwards.",
        consequences: [
          "HTTPS stops for this domain",
          "Stored key and certificate files are deleted",
        ],
        confirm: (name: string) => `Type ${name} to confirm`,
      },
    },
    actions: {
      more: "Domain actions",
      ssl: "SSL/TLS",
      dns: "DNS records",
      remove: "Remove domain",
      open: "Open site",
    },
    removeDialog: {
      title: "Remove Domain",
      description: `The domain stops being served. Its files stay in the ${w.project} home.`,
      consequences: ["Web server config of the domain", "Its certificates"],
      mainDescription: `The ${w.project} keeps running without a domain; visitors can no longer open it at this address. These are deleted:`,
      mainConsequences: [
        "Its certificates",
        "Its mailboxes and the mail in them",
        "Its uptime check",
      ],
      confirm: (name: string) => `Type ${name} to confirm`,
      submit: "Remove Domain",
      removed: "Domain removed",
    },
    form: {
      title: "Add Domain",
      submit: "Add Domain",
      added: (name: string) => `${name} added`,
      conflict: "This domain is already in use or the plan limit is reached.",
      invalid: "Check the domain name, document root or redirect URL.",
      nameSection: {
        title: "Domain",
        description: "Unique on this server.",
      },
      firstHint: `Becomes the address of this ${w.project}. What is already running stays as it is.`,
      name: "Domain Name",
      namePlaceholder: "shop.example.com",
      kind: "Type",
      kindHints: {
        domain: "Another site with its own document root.",
        subdomain: "A name under the main or an additional domain.",
        alias: "Same site as the main domain (httpdocs).",
        redirect: "Sends visitors to another address.",
      },
      targetSection: {
        title: "Content",
        description: "Where the domain's files live, or where it redirects.",
      },
      docroot: "Document Root",
      docrootHint: (home: string) =>
        `Folder inside ${home}. Leave empty for the domain name.`,
      aliasDocroot: "Serves httpdocs of the main domain.",
      redirectUrl: "Redirect To",
      redirectUrlPlaceholder: "https://example.com/",
      redirectCode: "Redirect Type",
      permanent: "301 Permanent",
      temporary: "302 Temporary",
      permanentKeep: "308 Permanent, keeps the method",
      temporaryKeep: "307 Temporary, keeps the method",
      keepPath: "Keep Path and Query",
      keepPathHint:
        "old.com/a?x=1 goes to the target followed by /a?x=1. The target must not have a ?query.",
      www: "Also Serve www",
      wwwHint:
        "Adds www.<domain> to the same site. On by default for registrable domains (example.com, example.com.tr), off for names under one (app.example.com). www needs its own DNS record.",
    },
    certificates: {
      title: "SSL Certificates",
      pageDescription: "Certificates issued for the domains on this server.",
      description: "All certificates on this server, soonest expiry first.",
      empty: {
        title: "No certificates yet",
        description:
          "Issue a Let's Encrypt certificate from a site's Domains tab.",
      },
      columns: {
        domain: "Domain",
        subscription: "Site",
        issuer: "Issuer",
        expires: "Expires",
        autoRenew: "Auto-Renew",
        status: "Status",
      },
      on: "On",
      off: "Off",
      renewFailed: "Renewal Failed",
      expiringSoon: "Expiring Soon",
      valid: "Valid",
      expired: "Expired",
    },
  },
  tr: {
    tabs: { overview: "Genel Bakış", domains: "Alan Adları" },
    title: "Alan Adları",
    description: `Her alan adının kendi web sunucusu ayarı ve çalışma ortamı var; PHP ve sistem kullanıcısını bu ${w.projeyle} paylaşır.`,
    add: "Alan Adı Ekle",
    usage: (used: number, max: number) =>
      max > 0
        ? `${max} alan adından ${used} tanesi kullanılıyor`
        : `${used} alan adı kullanılıyor · sınırsız`,
    limitReached: "Paketin alan adı sınırına ulaşıldı.",
    columns: {
      domain: "Alan Adı",
      kind: "Tür",
      target: "Belge Kökü / Hedef",
      dns: "DNS",
      ssl: "SSL",
      runtime: "Ortam",
      actions: "İşlemler",
    },
    list: {
      search: "Alan adı ara",
      empty: "Henüz alan adı yok",
      emptyHint: `Bu ${w.projeye} alan adı, alt alan adı, takma ad ya da yönlendirme ekle.`,
      noRuntime: "—",
      noDomain: "Henüz Alan Adı Yok",
      sslFilter: {
        none: "SSL Yok",
        valid: "Geçerli",
        soon: "Süresi Yaklaşıyor",
        expired: "Süresi Dolmuş",
        failed: "Yenileme Başarısız",
        selfsigned: "Geçici",
        cloudflare: "Cloudflare Arkasında",
      },
    },
    kinds: {
      main: "Ana",
      domain: "Alan Adı",
      subdomain: "Alt Alan Adı",
      alias: "Takma Ad",
      redirect: "Yönlendirme",
    },
    privateDns: {
      provider: "DNS sağlayıcısı",
      description:
        "Sunucunun Tailscale adreslerine yönlenen, proxy’siz DNS kayıtları oluşturun.",
      choose: "DNS sağlayıcısı seçin",
      noProvider:
        "Buradan adres kaydı oluşturmak için bir Cloudflare DNS sağlayıcısı yapılandırın.",
      create: "DNS Kayıtlarını Oluştur",
      replaceTitle: "Çakışan DNS kayıtları değiştirilsin mi?",
      replaceDescription:
        "Onaylarsanız çakışan kayıtlar silinir ve aşağıdaki proxy’siz kayıtlar oluşturulur.",
      existing: "Çakışan kayıtlar",
      desired: "Hedef kayıtlar",
      replace: "Kayıtları Değiştir",
      proxied: "proxy etkin",
      applied: "DNS kayıtları ayarlandı.",
      incomplete: (type: string, name: string, value: string) =>
        `Sağlayıcı ${type} ${name} → ${value} kaydındaki değişikliği doğrulamadı. Tekrar denemeden önce sağlayıcıyı kontrol edin.`,
      created: (count: number) => `Oluşturulan kayıt: ${count}`,
      removed: (count: number) => `Silinen kayıt: ${count}`,
    },
    tailscale: {
      title: "Tailscale",
      network: "Ağ",
      server: "Sunucu",
      addresses: "Adresler",
      unknown: "Bilinmiyor",
      loading: "Bağlantı kontrol ediliyor…",
      states: {
        connected: "Bağlı",
        signed_out:
          "Oturum kapalı. Sunucuda tailscale up komutunu çalıştırıp giriş yapın.",
        disconnected:
          "Bağlı değil. Bağlanmak için sunucuda tailscale up komutunu çalıştırın.",
        not_installed:
          "Tailscale kurulu değil. Sunucuya kurup tailscale up komutunu çalıştırın.",
        unavailable:
          "Bağlantı durumu okunamadı. Sunucuda tailscaled hizmetini kontrol edin.",
      },
      access:
        "Bu sunucuya erişim izni olan cihazlar özel alan adlarını açabilir. Kişileri veya cihazları Tailscale erişim kurallarından sınırlayın.",
    },
    privacy: {
      title: "Erişim",
      description: "Bu alan adını kimlerin açabileceği.",
      badge: "Özel",
      toggle: "Özel (Yalnızca Tailscale)",
      hint: "Yalnızca bu sunucunun Tailscale ağından sunulur. İnternetten bakınca sunucu bu adı tanımaz.",
      noHttp3: "Özel alan adlarında HTTP/3 yoktur.",
      madePrivate: "Alan adı artık özel",
      madePublic: "Alan adı artık herkese açık",
      publishTitle: "Alan Adını Herkese Aç",
      publishDescription: (name: string) =>
        `İnternetteki herkes ${name} adresini açabilecek. Aynı dosyaları sunan alan adları da onunla birlikte herkese açılır.`,
      publishSubmit: "Herkese Aç",
      dnsLead: "Özel alan adı.",
      dnsNote:
        "Adı, sunucunun aşağıda gösterilen Tailscale adresine yönlendir. Herkesin güvendiği bir sertifika adı açık sertifika kayıtlarına yazar; bu yüzden adın kendisi bir şey söylememeli.",
      noAddress:
        "Bu sunucunun henüz Tailscale adresi yok, özel alan adı sunulmuyor.",
      certificateLead: "Özel alan adı.",
      certificateNote:
        "Let's Encrypt ona HTTP üzerinden ulaşamaz: bir DNS sağlayıcısıyla DNS-01 ya da wildcard sertifika kullan. Sertifika adı açık sertifika kayıtlarına yazar.",
    },
    dns: {
      ok: "DNS Tamam",
      partial: "Kısmen Ayarlı",
      mismatch: "Başka Yeri Gösteriyor",
      missing: "Ayarlı Değil",
      unconfigured: "Kontrol Edilmedi",
      cloudflare: "Cloudflare Arkasında",
      cloudflareNote:
        "Bu alan adı Cloudflare üzerinden yayınlanıyor; ziyaretçiler sunucuya Cloudflare aracılığıyla ulaşır.",
      checking: "Kontrol Ediliyor",
      title: "DNS Kayıtları",
      description:
        "Bu kayıtları alan adının DNS sağlayıcısında ayarla. Kontrol adları şu an çözümler.",
      name: "Ad",
      type: "Tür",
      value: "Değer",
      found: "Çözümlenen",
      status: "Durum",
      recheck: "Tekrar Kontrol Et",
      nothingFound: "Çözümlenmiyor",
      noPublicIp:
        "Sunucunun genel adresi ayarlı değil (METRIAL_PUBLIC_IPV4 / METRIAL_PUBLIC_IPV6), kayıtlar karşılaştırılamıyor.",
      resolvesTo: "Çözümlenen",
    },
    ssl: {
      behindCloudflare: "Cloudflare Arkasında",
      cloudflareLead: "Cloudflare arkasında.",
      cloudflareNote:
        "Let's Encrypt bu sunucuya Cloudflare üzerinden ulaşır. Panel her siparişten önce, Let's Encrypt'in yaptığı gibi alan adı üzerinden bir test dosyası çeker.",
      probe: "Erişimi Test Et",
      probeOk: "Let's Encrypt bu sunucuya ulaşabiliyor.",
      probeOkNote: (names: string) => `Test dosyası ${names} üzerinden geldi.`,
      probeFailed: "Let's Encrypt bu sunucuya ulaşamıyor.",
      probeAt: (name: string, status: string) => `${name}: ${status}`,
      probeHints: {
        unreachable:
          "Ada HTTP (80. port) üzerinden ulaşılamadı. DNS kaydını ve güvenlik duvarını kontrol et.",
        cloudflare_challenge:
          "Cloudflare bir güvenlik doğrulamasıyla yanıt verdi (WAF, Bot Fight Mode veya Under Attack Mode). /.well-known/acme-challenge/ için güvenliği atlayan bir WAF özel kuralı ekle.",
        cloudflare_origin_tls:
          "Cloudflare HTTPS'e yönlendirdi (Always Use HTTPS veya bir yönlendirme kuralı) ve sunucunun geçici sertifikasını reddetti (SSL modu Full (strict)). /.well-known/acme-challenge/* için Always Use HTTPS'i bir Configuration Rule ile kapat ya da sertifika alınana kadar SSL modunu Full yap.",
        cloudflare_origin_down:
          "Cloudflare bu sunucuya ulaşamadı (520-524). Cloudflare'deki kaydın bu sunucuyu gösterdiğini ve 80 ile 443 portlarının açık olduğunu kontrol et.",
        redirect_rule:
          "Bir yönlendirme /.well-known/acme-challenge/ yolunu başka bir adrese gönderiyor. Bu yolu Cloudflare yönlendirme kurallarından ve Page Rules'tan hariç tut.",
        always_https:
          "İstek HTTPS'e yönlendirildi ve dosya gelmedi. /.well-known/acme-challenge/* için Always Use HTTPS'i kapat (Configuration Rule) veya yönlendirmeyi kaldır.",
        other_origin:
          "Dosya bu sunucuda sunuluyor, ama bu ada gelen genel isteğe başka bir sunucu yanıt verdi. Adın A/AAAA kaydını (Cloudflare'de: proxy'li kaydı) bu sunucuya yönlendir.",
        other_server:
          "Dosya gelmedi: bu ada başka bir sunucu yanıt veriyor (Cloudflare'deki A/AAAA kaydını kontrol et) ya da bir önbellek kuralı yolu değiştiriyor.",
      },
      none: "SSL Yok",
      expires: (date: string) => `${date} tarihine kadar`,
      expired: "Süresi Doldu",
      title: "SSL/TLS",
      description: "Bu alan adının sertifikası ve HTTPS ayarları.",
      current: "Sertifika",
      issuer: "Sağlayıcı",
      source: {
        letsencrypt: "Let's Encrypt",
        custom: "Özel",
        selfsigned: "Geçici, kendinden imzalı",
      },
      selfSignedBadge: "Geçici, kendinden imzalı",
      selfSignedLead: "Geçici, kendinden imzalı sertifika.",
      selfSignedNote:
        "Tarayıcılar bir kez uyarır. Alan adı bu sunucuyu gösterdikten sonraki bir saat içinde Let's Encrypt ile otomatik değiştirilir.",
      selfSignedTitle: "Geçici Sertifika",
      selfSignedHint:
        "DNS buraya dönmeden önce test için HTTPS (ör. içe aktarmadan sonra hosts dosyasıyla). Kendinden imzalı: tarayıcılar uyarır. Let's Encrypt ile otomatik değiştirilir.",
      selfSignedIssue: "Geçici Sertifika Kullan",
      selfSignedRenew: "Yenisini Oluştur",
      selfSignedDone: "Geçici sertifika kuruldu",
      names: "Adlar",
      expiresAt: "Bitiş",
      lastError: "Son Yenileme Hatası",
      noCertificate:
        "Henüz sertifika yok. Alan adı yalnızca HTTP ile sunuluyor.",
      letsEncrypt: "Let's Encrypt",
      letsEncryptHint:
        "Ücretsiz sertifika, otomatik yenilenir. Alan adı şimdiden bu sunucuyu göstermeli; www.<alan adı> sunuluyor ve çözümleniyorsa sertifikaya eklenir.",
      challenge: "Doğrulama Yöntemi",
      challengeHttp: "HTTP-01 (site 80. porttan erişilebilir olmalı)",
      challengeDns: "DNS-01 (DNS Sağlayıcı Üzerinden)",
      challengeHint:
        "DNS-01, internetten erişilemeyen sitelerde (özel ağ, izin listesi, proxy) de çalışır. Panel TXT kayıtlarını DNS sağlayıcı üzerinden ekler; seçim hatırlanır ve otomatik yenilemede kullanılır.",
      challengeIs: (provider: string | null) =>
        provider
          ? `Doğrulama: ${provider} üzerinden DNS-01`
          : "Doğrulama: DNS-01",
      challengeProvider: "DNS-01 İçin DNS Sağlayıcı",
      challengeNoProvider: "Bir DNS Sağlayıcı Seç",
      issue: "Sertifika Al",
      reissue: "Şimdi Yenile",
      issued: "Sertifika kuruldu",
      issueFailed: "Sertifika alınamadı",
      wildcard: "Wildcard",
      wildcardTitle: "Wildcard Sertifika",
      wildcardHint:
        "*.alanadi ve alan adının kendisi için tek sertifika (DNS-01). Yalnızca DNS sağlayıcısıyla otomatik yenilenir.",
      provider: "DNS Sağlayıcısı",
      providerManual: "Elle (TXT Kaydını Kendin Ekle)",
      providerHint:
        "Bu alan adı için kullanılır ve hatırlanır. Sağlayıcılar DNS sağlayıcıları sayfasında yönetilir.",
      providerIs: (name: string) => `DNS sağlayıcısı: ${name}`,
      wildcardIssue: "Wildcard Sertifika Al",
      wildcardReissue: "Wildcard Sertifikayı Yenile",
      wildcardIssued: "Wildcard sertifika kuruldu",
      wildcardPending: "TXT kaydını ekle, sonra doğrula",
      txtIntro:
        "Bu TXT kayıtlarını DNS sağlayıcında ekle, biraz bekle, sonra doğrula.",
      txtName: "Ad",
      txtValue: "Değer",
      copy: "Kopyala",
      copied: "Kopyalandı",
      verify: "Doğrula ve Al",
      upload: "Sertifika Yükle",
      uploadHint:
        "PEM özel anahtar ve sertifika zinciri (önce yaprak); alan adını ve sunuluyorsa www'yu kapsamalı.",
      privateKey: "Özel Anahtar",
      chain: "Sertifika Zinciri",
      uploadSubmit: "Sertifikayı Kur",
      uploaded: "Sertifika kuruldu",
      hostnames: {
        title: "Ana Makine Adları",
        description: "Bu sitenin yanıt verdiği adlar.",
        www: (name: string) => `www.${name} adresini de sun`,
        wwwHint:
          "www için bu sunucuyu gösteren ayrı bir DNS kaydı gerekir. Sertifikaya yalnızca çözümleniyorsa eklenir.",
        extra: "Ek Ana Bilgisayar Adları",
        extraHint:
          "Her satıra bir ad, en fazla 20. Site bu adlarda da yanıt verir ve uygulama özgün Host başlığını alır. Her biri için bu sunucuyu gösteren bir DNS kaydı gerekir; sonrasında sertifikayı yeniden alın (yalnızca çözümlenen adlar eklenir, diğerleri o zamana kadar HTTP üzerinden sunulur).",
        extraSave: "Adları Kaydet",
      },
      accessLog: {
        title: "Erişim Günlüğü",
        description: "Sitenin nginx erişim günlüğüne neler yazıldığı.",
        label: "Günlükteki İstek Adresleri",
        full: "Tam Adres (Sorgu Dizesiyle)",
        strip: "Yalnızca Yol (Sorgu Dizesi Yok)",
        off: "Erişim Günlüğü Tutma",
        hint: "Sorgu dizeleri belirteç, e-posta adresi ve sıfırlama kodu taşıyabilir. Yalnızca yol, bunları günlüğün dışında tutar; trafik istatistikleri çalışmaya devam eder.",
        offHint:
          "Bu site için hiçbir şey kaydedilmez; trafik istatistikleri ve erişim günlüğü görüntüleyicisi boş kalır.",
      },
      settings: "HTTPS Ayarları",
      settingsHint: "Sertifika kurulunca uygulanır.",
      forceHttps: "HTTP'yi HTTPS'e Yönlendir",
      hsts: "HSTS",
      hstsHint:
        "Tarayıcılar bir yıl boyunca yalnızca HTTPS kullanır. HTTPS çalışınca aç.",
      http3: "HTTP/3",
      autoRenew: "Otomatik Yenile",
      saved: "Ayarlar kaydedildi",
      remove: "Sertifikayı Kaldır",
      removed: "Sertifika kaldırıldı",
      removeDialog: {
        title: "Sertifikayı Kaldır",
        description: "Alan adı bundan sonra yalnızca HTTP ile sunulur.",
        consequences: [
          "Bu alan adında HTTPS durur",
          "Kayıtlı anahtar ve sertifika dosyaları silinir",
        ],
        confirm: (name: string) => `Onaylamak için ${name} yaz`,
      },
    },
    actions: {
      more: "Alan adı işlemleri",
      ssl: "SSL/TLS",
      dns: "DNS kayıtları",
      remove: "Alan adını kaldır",
      open: "Siteyi aç",
    },
    removeDialog: {
      title: "Alan Adını Kaldır",
      description: `Alan adı artık sunulmaz. Dosyaları ${w.proje} klasöründe kalır.`,
      consequences: ["Alan adının web sunucusu ayarı", "Sertifikaları"],
      mainDescription: `${w.Proje} alan adı olmadan çalışmayı sürdürür; ziyaretçiler artık bu adresten açamaz. Şunlar silinir:`,
      mainConsequences: [
        "Sertifikaları",
        "Posta kutuları ve içindeki e-postalar",
        "Erişilebilirlik kontrolü",
      ],
      confirm: (name: string) => `Onaylamak için ${name} yaz`,
      submit: "Alan Adını Kaldır",
      removed: "Alan adı kaldırıldı",
    },
    form: {
      title: "Alan Adı Ekle",
      submit: "Alan Adı Ekle",
      added: (name: string) => `${name} eklendi`,
      conflict: "Bu alan adı zaten kullanılıyor ya da paket sınırına ulaşıldı.",
      invalid:
        "Alan adını, belge kökünü ya da yönlendirme adresini kontrol et.",
      nameSection: {
        title: "Alan Adı",
        description: "Bu sunucuda benzersiz olmalı.",
      },
      firstHint: `Bu ${w.projenin} adresi olur. Çalışan hiçbir şey değişmez.`,
      name: "Alan Adı",
      namePlaceholder: "magaza.ornek.com",
      kind: "Tür",
      kindHints: {
        domain: "Kendi belge kökü olan başka bir site.",
        subdomain: "Ana ya da ek alan adının altında bir ad.",
        alias: "Ana alan adıyla aynı site (httpdocs).",
        redirect: "Ziyaretçileri başka bir adrese gönderir.",
      },
      targetSection: {
        title: "İçerik",
        description: "Alan adının dosyalarının yeri ya da yönlendirdiği adres.",
      },
      docroot: "Belge Kökü",
      docrootHint: (home: string) =>
        `${home} içinde bir klasör. Boş bırakırsan alan adı kullanılır.`,
      aliasDocroot: "Ana alan adının httpdocs klasörünü sunar.",
      redirectUrl: "Yönlendirilecek Adres",
      redirectUrlPlaceholder: "https://ornek.com/",
      redirectCode: "Yönlendirme Türü",
      permanent: "301 Kalıcı",
      temporary: "302 Geçici",
      permanentKeep: "308 Kalıcı, yöntemi korur",
      temporaryKeep: "307 Geçici, yöntemi korur",
      keepPath: "Yolu ve Sorguyu Koru",
      keepPathHint:
        "eski.com/a?x=1 adresi, hedefin ardından /a?x=1 ile açılır. Hedefte ?sorgu olmamalı.",
      www: "www ile de Sun",
      wwwHint:
        "www.<alan adı> aynı siteye eklenir. Kayıt edilebilir alan adlarında (example.com, example.com.tr) varsayılan açık, bunların altındaki adlarda (app.example.com) kapalı. www için ayrı bir DNS kaydı gerekir.",
    },
    certificates: {
      title: "SSL Sertifikaları",
      pageDescription: "Bu sunucudaki alan adları için verilen sertifikalar.",
      description: "Bu sunucudaki tüm sertifikalar, bitişi en yakın olan önce.",
      empty: {
        title: "Henüz sertifika yok",
        description:
          "Bir sitenin Alan adları sekmesinden Let's Encrypt sertifikası al.",
      },
      columns: {
        domain: "Alan Adı",
        subscription: "Site",
        issuer: "Sağlayıcı",
        expires: "Bitiş",
        autoRenew: "Otomatik Yenileme",
        status: "Durum",
      },
      on: "Açık",
      off: "Kapalı",
      renewFailed: "Yenileme Başarısız",
      expiringSoon: "Yakında Bitiyor",
      valid: "Geçerli",
      expired: "Süresi Doldu",
    },
  },
}))
