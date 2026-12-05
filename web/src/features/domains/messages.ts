import { defineMessages } from "@/i18n"

export const domainsMessages = defineMessages({
  en: {
    tabs: { overview: "Overview", domains: "Domains" },
    title: "Domains",
    description:
      "Every domain gets its own web server config and runtime, and shares this subscription's PHP and system user.",
    add: "Add domain",
    usage: (used: number, max: number) =>
      max > 0
        ? `${used} of ${max} domains used`
        : `${used} ${used === 1 ? "domain" : "domains"} used · unlimited`,
    limitReached: "The plan's domain limit is reached.",
    columns: {
      domain: "Domain",
      kind: "Type",
      target: "Document root / target",
      dns: "DNS",
      ssl: "SSL",
      runtime: "Runtime",
      actions: "Actions",
    },
    list: {
      search: "Search domains",
      empty: "No domains yet",
      emptyHint:
        "Add a domain, subdomain, alias or redirect to this subscription.",
      noRuntime: "—",
      sslFilter: {
        none: "No SSL",
        valid: "Valid",
        soon: "Expiring soon",
        expired: "Expired",
        failed: "Renewal failed",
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
    dns: {
      ok: "DNS OK",
      partial: "Partly set",
      mismatch: "Points elsewhere",
      missing: "Not set",
      unconfigured: "Not checked",
      cloudflare: "Behind Cloudflare",
      cloudflareNote:
        "Cloudflare proxies this domain; visitors reach the server through Cloudflare.",
      checking: "Checking",
      title: "DNS records",
      description:
        "Set these records at the domain's DNS provider. The check resolves the names now.",
      name: "Name",
      type: "Type",
      value: "Value",
      found: "Resolves to",
      status: "Status",
      recheck: "Check again",
      nothingFound: "Not resolving",
      noPublicIp:
        "The server's public address is not configured (METRIAL_PUBLIC_IPV4 / METRIAL_PUBLIC_IPV6), so records cannot be compared.",
      resolvesTo: "Resolves to",
    },
    ssl: {
      behindCloudflare: "Behind Cloudflare",
      cloudflareLead: "Behind Cloudflare.",
      cloudflareNote:
        "Let's Encrypt reaches this server through Cloudflare. Before each order the panel fetches a test file through the domain, the way Let's Encrypt does.",
      probe: "Test reachability",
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
      selfSignedTitle: "Temporary certificate",
      selfSignedHint:
        "HTTPS for testing before the DNS points here (e.g. through the hosts file after an import). Self-signed: browsers warn. Replaced by Let's Encrypt automatically.",
      selfSignedIssue: "Use a temporary certificate",
      selfSignedRenew: "Make a new one",
      selfSignedDone: "Temporary certificate installed",
      names: "Names",
      expiresAt: "Expires",
      lastError: "Last renewal error",
      noCertificate: "No certificate yet. The domain is served over HTTP only.",
      letsEncrypt: "Let's Encrypt",
      letsEncryptHint:
        "Free certificate, renewed automatically. The domain must already point to this server; www.<domain> is included when it is served and resolves.",
      challenge: "Validation method",
      challengeHttp: "HTTP-01 (the site must be reachable on port 80)",
      challengeDns: "DNS-01 (through a DNS provider)",
      challengeHint:
        "DNS-01 also works for sites that are not reachable from the internet (private network, allowlist, proxy). The panel publishes the TXT records through the DNS provider; it is remembered and used for automatic renewals.",
      challengeIs: (provider: string | null) =>
        provider
          ? `Validation: DNS-01 through ${provider}`
          : "Validation: DNS-01",
      challengeProvider: "DNS provider for DNS-01",
      challengeNoProvider: "Choose a DNS provider",
      issue: "Get certificate",
      reissue: "Renew now",
      issued: "Certificate installed",
      issueFailed: "Couldn't get a certificate",
      wildcard: "Wildcard",
      wildcardTitle: "Wildcard certificate",
      wildcardHint:
        "One certificate for *.domain and the domain itself (DNS-01). Renews automatically only with a DNS provider.",
      provider: "DNS provider",
      providerManual: "Manual (add the TXT record yourself)",
      providerHint:
        "Used and remembered for this domain. Providers are managed under DNS providers.",
      providerIs: (name: string) => `DNS provider: ${name}`,
      wildcardIssue: "Get wildcard certificate",
      wildcardReissue: "Renew wildcard certificate",
      wildcardIssued: "Wildcard certificate installed",
      wildcardPending: "Add the TXT record, then verify",
      txtIntro:
        "Add these TXT records at your DNS provider, wait a moment, then verify.",
      txtName: "Name",
      txtValue: "Value",
      copy: "Copy",
      copied: "Copied",
      verify: "Verify and issue",
      upload: "Upload certificate",
      uploadHint:
        "PEM private key and certificate chain (leaf first) covering the domain and www when served.",
      privateKey: "Private key",
      chain: "Certificate chain",
      uploadSubmit: "Install certificate",
      uploaded: "Certificate installed",
      hostnames: {
        title: "Hostnames",
        description: "Names this site answers to.",
        www: (name: string) => `Serve www.${name}`,
        wwwHint:
          "www needs its own DNS record pointing here. Certificates include it only when it resolves.",
        extra: "Extra host names",
        extraHint:
          "One per line, at most 20. The site also answers on these names and the app receives the original Host header. Each needs a DNS record pointing here; order the certificate again afterwards (only names that resolve are included, the others are served over HTTP until then).",
        extraSave: "Save host names",
      },
      accessLog: {
        title: "Access log",
        description: "What the site's nginx access log records.",
        label: "Request URLs in the log",
        full: "Full URL (with query string)",
        strip: "Path only (no query string)",
        off: "No access log",
        hint: "Query strings can hold tokens, email addresses and reset codes. Path only keeps them out of the log; traffic statistics still work.",
        offHint:
          "Nothing is logged for this site, so its traffic statistics and the access log viewer stay empty.",
      },
      settings: "HTTPS settings",
      settingsHint: "Applied once a certificate is installed.",
      forceHttps: "Redirect HTTP to HTTPS",
      hsts: "HSTS",
      hstsHint: "Browsers only use HTTPS for a year. Turn on when HTTPS works.",
      http3: "HTTP/3",
      autoRenew: "Auto-renew",
      saved: "Settings saved",
      remove: "Remove certificate",
      removed: "Certificate removed",
      removeDialog: {
        title: "Remove certificate",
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
      title: "Remove domain",
      description:
        "The domain stops being served. Its files stay in the subscription home.",
      consequences: ["Web server config of the domain", "Its certificates"],
      confirm: (name: string) => `Type ${name} to confirm`,
      submit: "Remove domain",
      removed: "Domain removed",
    },
    form: {
      title: "Add domain",
      submit: "Add domain",
      added: (name: string) => `${name} added`,
      conflict: "This domain is already in use or the plan limit is reached.",
      invalid: "Check the domain name, document root or redirect URL.",
      nameSection: {
        title: "Domain",
        description: "Unique across all subscriptions.",
      },
      name: "Domain name",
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
      docroot: "Document root",
      docrootHint: (home: string) =>
        `Folder inside ${home}. Leave empty for the domain name.`,
      aliasDocroot: "Serves httpdocs of the main domain.",
      redirectUrl: "Redirect to",
      redirectUrlPlaceholder: "https://example.com/",
      redirectCode: "Redirect type",
      permanent: "301 Permanent",
      temporary: "302 Temporary",
      permanentKeep: "308 Permanent, keeps the method",
      temporaryKeep: "307 Temporary, keeps the method",
      keepPath: "Keep path and query",
      keepPathHint:
        "old.com/a?x=1 goes to the target followed by /a?x=1. The target must not have a ?query.",
      www: "Also serve www",
      wwwHint:
        "Adds www.<domain> to the same site. On by default for registrable domains (example.com, example.com.tr), off for names under one (app.example.com). www needs its own DNS record.",
    },
    certificates: {
      title: "SSL certificates",
      pageDescription: "Certificates issued for the domains on this server.",
      description: "All certificates on this server, soonest expiry first.",
      empty: {
        title: "No certificates yet",
        description:
          "Issue a Let's Encrypt certificate from a subscription's Domains tab.",
      },
      columns: {
        domain: "Domain",
        subscription: "Subscription",
        issuer: "Issuer",
        expires: "Expires",
        autoRenew: "Auto-renew",
        status: "Status",
      },
      on: "On",
      off: "Off",
      renewFailed: "Renewal failed",
      expiringSoon: "Expiring soon",
      valid: "Valid",
      expired: "Expired",
    },
  },
  tr: {
    tabs: { overview: "Genel bakış", domains: "Alan adları" },
    title: "Alan adları",
    description:
      "Her alan adının kendi web sunucusu ayarı ve çalışma ortamı var; PHP ve sistem kullanıcısını bu abonelikle paylaşır.",
    add: "Alan adı ekle",
    usage: (used: number, max: number) =>
      max > 0
        ? `${max} alan adından ${used} tanesi kullanılıyor`
        : `${used} alan adı kullanılıyor · sınırsız`,
    limitReached: "Paketin alan adı sınırına ulaşıldı.",
    columns: {
      domain: "Alan adı",
      kind: "Tür",
      target: "Belge kökü / hedef",
      dns: "DNS",
      ssl: "SSL",
      runtime: "Ortam",
      actions: "İşlemler",
    },
    list: {
      search: "Alan adı ara",
      empty: "Henüz alan adı yok",
      emptyHint:
        "Bu aboneliğe alan adı, alt alan adı, takma ad ya da yönlendirme ekle.",
      noRuntime: "—",
      sslFilter: {
        none: "SSL yok",
        valid: "Geçerli",
        soon: "Süresi yaklaşıyor",
        expired: "Süresi dolmuş",
        failed: "Yenileme başarısız",
        selfsigned: "Geçici",
        cloudflare: "Cloudflare arkasında",
      },
    },
    kinds: {
      main: "Ana",
      domain: "Alan adı",
      subdomain: "Alt alan adı",
      alias: "Takma ad",
      redirect: "Yönlendirme",
    },
    dns: {
      ok: "DNS tamam",
      partial: "Kısmen ayarlı",
      mismatch: "Başka yeri gösteriyor",
      missing: "Ayarlı değil",
      unconfigured: "Kontrol edilmedi",
      cloudflare: "Cloudflare arkasında",
      cloudflareNote:
        "Bu alan adı Cloudflare üzerinden yayınlanıyor; ziyaretçiler sunucuya Cloudflare aracılığıyla ulaşır.",
      checking: "Kontrol ediliyor",
      title: "DNS kayıtları",
      description:
        "Bu kayıtları alan adının DNS sağlayıcısında ayarla. Kontrol adları şu an çözümler.",
      name: "Ad",
      type: "Tür",
      value: "Değer",
      found: "Çözümlenen",
      status: "Durum",
      recheck: "Tekrar kontrol et",
      nothingFound: "Çözümlenmiyor",
      noPublicIp:
        "Sunucunun genel adresi ayarlı değil (METRIAL_PUBLIC_IPV4 / METRIAL_PUBLIC_IPV6), kayıtlar karşılaştırılamıyor.",
      resolvesTo: "Çözümlenen",
    },
    ssl: {
      behindCloudflare: "Cloudflare arkasında",
      cloudflareLead: "Cloudflare arkasında.",
      cloudflareNote:
        "Let's Encrypt bu sunucuya Cloudflare üzerinden ulaşır. Panel her siparişten önce, Let's Encrypt'in yaptığı gibi alan adı üzerinden bir test dosyası çeker.",
      probe: "Erişimi test et",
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
      none: "SSL yok",
      expires: (date: string) => `${date} tarihine kadar`,
      expired: "Süresi doldu",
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
      selfSignedTitle: "Geçici sertifika",
      selfSignedHint:
        "DNS buraya dönmeden önce test için HTTPS (ör. içe aktarmadan sonra hosts dosyasıyla). Kendinden imzalı: tarayıcılar uyarır. Let's Encrypt ile otomatik değiştirilir.",
      selfSignedIssue: "Geçici sertifika kullan",
      selfSignedRenew: "Yenisini oluştur",
      selfSignedDone: "Geçici sertifika kuruldu",
      names: "Adlar",
      expiresAt: "Bitiş",
      lastError: "Son yenileme hatası",
      noCertificate:
        "Henüz sertifika yok. Alan adı yalnızca HTTP ile sunuluyor.",
      letsEncrypt: "Let's Encrypt",
      letsEncryptHint:
        "Ücretsiz sertifika, otomatik yenilenir. Alan adı şimdiden bu sunucuyu göstermeli; www.<alan adı> sunuluyor ve çözümleniyorsa sertifikaya eklenir.",
      challenge: "Doğrulama yöntemi",
      challengeHttp: "HTTP-01 (site 80. porttan erişilebilir olmalı)",
      challengeDns: "DNS-01 (DNS sağlayıcı üzerinden)",
      challengeHint:
        "DNS-01, internetten erişilemeyen sitelerde (özel ağ, izin listesi, proxy) de çalışır. Panel TXT kayıtlarını DNS sağlayıcı üzerinden ekler; seçim hatırlanır ve otomatik yenilemede kullanılır.",
      challengeIs: (provider: string | null) =>
        provider
          ? `Doğrulama: ${provider} üzerinden DNS-01`
          : "Doğrulama: DNS-01",
      challengeProvider: "DNS-01 için DNS sağlayıcı",
      challengeNoProvider: "Bir DNS sağlayıcı seç",
      issue: "Sertifika al",
      reissue: "Şimdi yenile",
      issued: "Sertifika kuruldu",
      issueFailed: "Sertifika alınamadı",
      wildcard: "Wildcard",
      wildcardTitle: "Wildcard sertifika",
      wildcardHint:
        "*.alanadi ve alan adının kendisi için tek sertifika (DNS-01). Yalnızca DNS sağlayıcısıyla otomatik yenilenir.",
      provider: "DNS sağlayıcısı",
      providerManual: "Elle (TXT kaydını kendin ekle)",
      providerHint:
        "Bu alan adı için kullanılır ve hatırlanır. Sağlayıcılar DNS sağlayıcıları sayfasında yönetilir.",
      providerIs: (name: string) => `DNS sağlayıcısı: ${name}`,
      wildcardIssue: "Wildcard sertifika al",
      wildcardReissue: "Wildcard sertifikayı yenile",
      wildcardIssued: "Wildcard sertifika kuruldu",
      wildcardPending: "TXT kaydını ekle, sonra doğrula",
      txtIntro:
        "Bu TXT kayıtlarını DNS sağlayıcında ekle, biraz bekle, sonra doğrula.",
      txtName: "Ad",
      txtValue: "Değer",
      copy: "Kopyala",
      copied: "Kopyalandı",
      verify: "Doğrula ve al",
      upload: "Sertifika yükle",
      uploadHint:
        "PEM özel anahtar ve sertifika zinciri (önce yaprak); alan adını ve sunuluyorsa www'yu kapsamalı.",
      privateKey: "Özel anahtar",
      chain: "Sertifika zinciri",
      uploadSubmit: "Sertifikayı kur",
      uploaded: "Sertifika kuruldu",
      hostnames: {
        title: "Ana makine adları",
        description: "Bu sitenin yanıt verdiği adlar.",
        www: (name: string) => `www.${name} adresini de sun`,
        wwwHint:
          "www için bu sunucuyu gösteren ayrı bir DNS kaydı gerekir. Sertifikaya yalnızca çözümleniyorsa eklenir.",
        extra: "Ek ana bilgisayar adları",
        extraHint:
          "Her satıra bir ad, en fazla 20. Site bu adlarda da yanıt verir ve uygulama özgün Host başlığını alır. Her biri için bu sunucuyu gösteren bir DNS kaydı gerekir; sonrasında sertifikayı yeniden alın (yalnızca çözümlenen adlar eklenir, diğerleri o zamana kadar HTTP üzerinden sunulur).",
        extraSave: "Adları kaydet",
      },
      accessLog: {
        title: "Erişim günlüğü",
        description: "Sitenin nginx erişim günlüğüne neler yazıldığı.",
        label: "Günlükteki istek adresleri",
        full: "Tam adres (sorgu dizesiyle)",
        strip: "Yalnızca yol (sorgu dizesi yok)",
        off: "Erişim günlüğü tutma",
        hint: "Sorgu dizeleri belirteç, e-posta adresi ve sıfırlama kodu taşıyabilir. Yalnızca yol, bunları günlüğün dışında tutar; trafik istatistikleri çalışmaya devam eder.",
        offHint:
          "Bu site için hiçbir şey kaydedilmez; trafik istatistikleri ve erişim günlüğü görüntüleyicisi boş kalır.",
      },
      settings: "HTTPS ayarları",
      settingsHint: "Sertifika kurulunca uygulanır.",
      forceHttps: "HTTP'yi HTTPS'e yönlendir",
      hsts: "HSTS",
      hstsHint:
        "Tarayıcılar bir yıl boyunca yalnızca HTTPS kullanır. HTTPS çalışınca aç.",
      http3: "HTTP/3",
      autoRenew: "Otomatik yenile",
      saved: "Ayarlar kaydedildi",
      remove: "Sertifikayı kaldır",
      removed: "Sertifika kaldırıldı",
      removeDialog: {
        title: "Sertifikayı kaldır",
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
      title: "Alan adını kaldır",
      description:
        "Alan adı artık sunulmaz. Dosyaları abonelik klasöründe kalır.",
      consequences: ["Alan adının web sunucusu ayarı", "Sertifikaları"],
      confirm: (name: string) => `Onaylamak için ${name} yaz`,
      submit: "Alan adını kaldır",
      removed: "Alan adı kaldırıldı",
    },
    form: {
      title: "Alan adı ekle",
      submit: "Alan adı ekle",
      added: (name: string) => `${name} eklendi`,
      conflict: "Bu alan adı zaten kullanılıyor ya da paket sınırına ulaşıldı.",
      invalid:
        "Alan adını, belge kökünü ya da yönlendirme adresini kontrol et.",
      nameSection: {
        title: "Alan adı",
        description: "Tüm aboneliklerde benzersiz olmalı.",
      },
      name: "Alan adı",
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
      docroot: "Belge kökü",
      docrootHint: (home: string) =>
        `${home} içinde bir klasör. Boş bırakırsan alan adı kullanılır.`,
      aliasDocroot: "Ana alan adının httpdocs klasörünü sunar.",
      redirectUrl: "Yönlendirilecek adres",
      redirectUrlPlaceholder: "https://ornek.com/",
      redirectCode: "Yönlendirme türü",
      permanent: "301 Kalıcı",
      temporary: "302 Geçici",
      permanentKeep: "308 Kalıcı, yöntemi korur",
      temporaryKeep: "307 Geçici, yöntemi korur",
      keepPath: "Yolu ve sorguyu koru",
      keepPathHint:
        "eski.com/a?x=1 adresi, hedefin ardından /a?x=1 ile açılır. Hedefte ?sorgu olmamalı.",
      www: "www ile de sun",
      wwwHint:
        "www.<alan adı> aynı siteye eklenir. Kayıt edilebilir alan adlarında (example.com, example.com.tr) varsayılan açık, bunların altındaki adlarda (app.example.com) kapalı. www için ayrı bir DNS kaydı gerekir.",
    },
    certificates: {
      title: "SSL sertifikaları",
      pageDescription: "Bu sunucudaki alan adları için verilen sertifikalar.",
      description: "Bu sunucudaki tüm sertifikalar, bitişi en yakın olan önce.",
      empty: {
        title: "Henüz sertifika yok",
        description:
          "Bir aboneliğin Alan adları sekmesinden Let's Encrypt sertifikası al.",
      },
      columns: {
        domain: "Alan adı",
        subscription: "Abonelik",
        issuer: "Sağlayıcı",
        expires: "Bitiş",
        autoRenew: "Otomatik yenileme",
        status: "Durum",
      },
      on: "Açık",
      off: "Kapalı",
      renewFailed: "Yenileme başarısız",
      expiringSoon: "Yakında bitiyor",
      valid: "Geçerli",
      expired: "Süresi doldu",
    },
  },
})
