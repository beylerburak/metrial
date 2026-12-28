import { defineRecordMessages } from "./messages"

/** Named values the server sends with a templated message (`params`). */
type ErrorParams = Record<string, string>

/**
 * A text, or one that takes the number the server reported (`limit`) or the named values of
 * a templated message (`params`).
 */
type ErrorText = string | ((limit: number, params: ErrorParams) => string)

/** A text from the message's named values; the server's own words when one is missing. */
const withParams =
  (names: string[], text: (p: ErrorParams) => string) =>
  (_: number, p: ErrorParams) =>
    names.every((n) => p[n] !== undefined) ? text(p) : ""

/**
 * Localized texts for the stable error codes of the API (`{ error, code }`).
 * Generic codes (`invalid`, `conflict`, `internal`) are left out on purpose: for those the
 * caller's context text or the server's own message says more.
 */
export const errorCodeMessages = defineRecordMessages<
  Record<string, ErrorText>
>((w) => ({
  en: {
    private_no_address:
      "This server has no Tailscale address, so nothing could reach a private domain.",
    private_would_publish: withParams(
      ["name"],
      (p) =>
        `${p.name} is private, and this domain would publish what it serves.`
    ),
    private_shared_files: withParams(
      ["name"],
      (p) => `${p.name} serves the same files publicly. Make it private first.`
    ),
    private_needs_domain: `A ${w.project} without a domain cannot be private. Add a domain first.`,
    private_redirect: withParams(
      ["from", "name"],
      (p) =>
        `${p.from} redirects to the private domain ${p.name}; a public redirect would give its name away.`
    ),
    private_mail_on: withParams(
      ["name"],
      (p) =>
        `Turn mail off for ${p.name} first: its mail and webmail names are public.`
    ),
    private_no_mail: withParams(
      ["name"],
      (p) =>
        `${p.name} is private: mail cannot be on, because its mail and webmail names are public.`
    ),
    private_no_probe: withParams(
      ["name"],
      (p) =>
        `${p.name} is private: no request from outside reaches it, so there is nothing to check.`
    ),
    private_no_uptime: withParams(
      ["name"],
      (p) => `${p.name} is private: the uptime check cannot reach it.`
    ),
    private_no_http3: withParams(
      ["name"],
      (p) => `${p.name} is private: private domains have no HTTP/3.`
    ),
    private_needs_dns01: withParams(
      ["name"],
      (p) =>
        `${p.name} is private: Let's Encrypt cannot reach it over HTTP. Use the DNS-01 challenge with a DNS provider.`
    ),
    invalid_email: "Enter a valid email address.",
    name_required: "Enter a name.",
    invalid_phone: "Enter a valid phone number.",
    too_long: (n) => `This is too long (at most ${n} characters).`,
    invalid_domain: "Enter a valid domain name, like example.com.",
    server_name_reserved: withParams(
      ["name", "reserved"],
      (p) => `${p.name} is reserved for a server service (${p.reserved}).`
    ),
    mail_dns_required: withParams(
      ["domain"],
      (p) =>
        `To enable mail for ${p.domain}, point its MX record to a mail host on this server, or point its A/AAAA record to this server's public IP.`
    ),
    certificate_dns_required: withParams(
      ["name", "host"],
      (p) =>
        `To request a certificate for ${p.name}, point the A/AAAA record for ${p.host} to this server's public IP or proxy the name through Cloudflare.`
    ),
    end_in_past: "The end date is in the past.",
    end_before_start: "The end date must not be before the start date.",
    invalid_php_version: "This PHP version is not valid.",
    negative_limit: "Limits must not be negative.",
    invalid_repo_url:
      "Enter a valid repository URL (https://, ssh:// or user@host:path).",
    invalid_branch: "Enter a valid branch name.",
    confirm_mismatch: "The confirmation does not match.",
    nothing_to_change: "Nothing to change.",
    password_mismatch: "The passwords do not match.",
    password_too_short: (n) => `The password needs at least ${n} characters.`,
    wrong_password: "The current password is not correct.",
    invalid_totp: "That code is not valid. Try again.",
    user_exists: "A login with this email already exists.",
    totp_already_enabled: "Two-factor authentication is already on.",
    totp_not_started: "Start the two-factor setup again.",
    last_admin: "The last admin cannot be removed or disabled.",
    own_login: "You cannot disable your own login.",
    invite_not_found: "This link is not valid or has expired.",
    invalid_domain_kind: "Choose a domain, subdomain, alias or redirect.",
    invalid_redirect_url: "Enter a redirect URL like https://example.com/path.",
    redirect_to_self: "A domain cannot redirect to itself.",
    invalid_redirect_code: "The redirect code must be 301, 302, 307 or 308.",
    invalid_docroot:
      "Use a relative folder like site/public for the document root.",
    subdomain_outside: `A subdomain must be under a domain of this ${w.project}.`,
    invalid_database_name:
      "Use a-z, 0-9 and _ for the database name (at most 32 characters with the prefix).",
    password_required: "Enter the database password.",
    dump_not_utf8: "The dump is not valid UTF-8.",
    dump_too_large: (n) => `The dump is larger than ${n} MB; use the CLI.`,
    import_failed: "The import failed.",
    acme_failed: "Let's Encrypt could not issue the certificate.",
    dns_txt_missing:
      "The TXT record is not visible on the name servers yet. Check it and try again in a minute.",
    dns_failed: "The DNS provider could not publish the TXT record.",
    dns_manual_renewal:
      "A wildcard certificate renews automatically only with a DNS provider. Issue it again and verify the TXT record.",
    invalid_dns_provider_name: "Enter a name for the DNS provider.",
    invalid_dns_provider_token: "The API token is not valid.",
    invalid_dns_provider_url: "The URL is not valid.",
    invalid_dns_provider_kind: "Unknown DNS provider type.",
    dns_provider_token_required: "Enter the API token.",
    dns_provider_in_use: (n) =>
      `${n} domain(s) still use this DNS provider; change them first.`,
    backup_quota_count: (n) =>
      `The plan allows ${n} local backup(s). Delete one first.`,
    backup_quota_size: (n) =>
      `The plan allows ${n} MB of local backups. Delete one first.`,
    auto_renew_letsencrypt_only:
      "Auto-renew works for Let's Encrypt certificates only.",
    invalid_path: "This path is not valid.",
    limit_exceeded: "A limit was exceeded.",
    upload_too_large: (n) =>
      `The file is larger than the upload limit of ${n} MB.`,
    invalid_mode: "Enter permissions as an octal number like 644.",
    archive_not_zip: "The archive name must end in .zip.",
    unsupported_archive: "Unsupported archive: use .zip, .tar.gz or .tgz.",
    move_into_itself: "A folder cannot be moved into itself.",
    home_folder: "The home folder itself cannot be changed.",
    nothing_selected: "Nothing is selected.",
    invalid_token_name: "Token names use 1-40 characters of a-z, 0-9, . _ -.",
    search_empty: "Enter a search term.",
    search_too_long: "The search term is too long.",
    reference_missing: "A referenced record no longer exists.",
    out_of_range: "A value is out of range.",
    already_exists: "This already exists.",
    domain_in_use: "This domain is already in use.",
    project_name_taken: "Another project already has this name.",
    project_name_required:
      "This project was created by name, so the name can't be empty.",
    project_name_invalid:
      'A project name has at least one letter, at most 60 characters and no < > " or \\.',
    customer_needs_domain:
      "A customer's subscription needs a domain. Add one to the project first.",
    customer_project_name:
      "A customer's subscription goes by its domain, not by a name.",
    project_without_domain: `This ${w.project} has no domain yet. Add one first.`,
    domain_of_other_subscription: `This name is under a domain of another ${w.project}.`,
    domain_limit: (n) =>
      `The plan allows ${n} domain(s) including the main domain.`,
    database_limit: (n) =>
      `The plan allows ${n} database(s) for this ${w.project}.`,
    subscription_suspended: `The ${w.project} is suspended.`,
    deployment_running: "A deployment is running; wait for it to finish.",
    term_ended: "The term has ended; extend the end date first.",
    term_not_ended: "The term has not ended yet.",
    plan_in_use: (n) =>
      `The plan is used by ${n} subscription(s); move or delete them first.`,
    customer_in_use: (n) =>
      `The customer has ${n} subscription(s); move or delete them first.`,
    disk_full: "Not enough disk space left in the plan.",
    invalid_mail_address:
      "Use a-z, 0-9, dot, - and _ before the @ (no dot at the start or end).",
    invalid_mail_target: "Enter valid email addresses, like name@example.com.",
    mail_target_required: "Enter at least one target address.",
    mail_alias_to_itself: "An address cannot forward to itself.",
    mail_keep_copy_needs_targets:
      "Without forward addresses the mailbox always keeps its mail.",
    invalid_mail_password: "The password needs 8 to 128 characters.",
    invalid_quota: "Enter a quota in MB.",
    quota_required:
      "The plan has a disk limit, so the quota cannot be unlimited.",
    autoreply_incomplete: "An auto-reply needs a subject and a text.",
    mail_kind_unsupported:
      "Mail works on main domains, additional domains and subdomains.",
    mailbox_limit: (n) =>
      `The plan allows ${n} mailbox(es) for this ${w.project}.`,
    mail_disk_full: (n) => `The plan's disk allows ${n} MB more for mailboxes.`,
    quota_over_plan_disk: (n) =>
      `The quota cannot exceed the plan's disk (${n} MB). Use 0 for unlimited.`,
    subscription_disk_full: `The ${w.project}'s disk is full, so no new mailbox can be added.`,
    mail_address_taken: "A mailbox or alias with this address exists.",
    mail_not_enabled: "Mail is not enabled for this domain.",
    permission_denied: "Permission denied.",
    upload_offset_mismatch: "The upload got out of step; try again.",
    engine_disabled: "This database engine is not configured on this server.",
    directory_not_empty: "The folder is not empty.",
    subscription_not_found: `This ${w.project} no longer exists.`,
    customer_not_found: "This customer no longer exists.",
    plan_not_found: "This plan no longer exists.",
    domain_not_found: "This domain no longer exists.",
    database_not_found: "This database no longer exists.",
    file_not_found: "This file or folder no longer exists.",
    git_repository_not_found: "No repository is connected.",
    deployment_not_found: "This deployment no longer exists.",
    certificate_not_found: "This domain has no certificate.",
    cron_job_not_found: "This cron job no longer exists.",
    invalid_schedule:
      "Not a valid schedule. Use 5 fields (minute hour day month weekday) or @daily, @hourly, ...",
    invalid_timeout: "The timeout must be 1 to 86400 seconds.",
    invalid_command: "Enter a command (at most 4096 characters).",
    invalid_runtime: "Choose static, PHP or Node.js.",
    invalid_workdir:
      "The working directory must be a relative path of letters, digits, '.', '_' and '-'.",
    redirect_no_runtime: "A redirect has no runtime.",
    invalid_env:
      "Variable names use letters, digits and _ (not PORT, HOST, HOME, USER, LOGNAME).",
    env_value_required: "A new variable needs a value.",
    env_duplicate: "A variable name is used twice.",
    invalid_cpu_limit: "CPU must be 0 (unlimited) to 6400 %.",
    invalid_memory_limit: "Memory must be 0 (unlimited) or 16 to 1048576 MB.",
    invalid_tasks_limit: "Processes must be 0 (unlimited) to 1000000.",
    cron_limit: (n) => `A ${w.project} can have at most ${n} cron jobs.`,
    not_an_app: "This domain does not run a Node.js app.",
    no_free_port: "No free app port is left on this server.",
    unauthorized: "Your session has expired. Sign in again.",
    invalid_credentials: "Wrong email or password.",
    forbidden: "You don't have access to this.",
    trusted_admin_only: `Only an admin can do this on a trusted project: its containers may run as root.`,
    plan_backup_operator_only:
      "This backup was made by a server backup plan. Only the server operator can delete it.",
    trusted_confirm_required: `Confirm what stays in place before making the project trusted.`,
    admin_only_confirm_required: `Confirm what stays in place before hiding the project from staff.`,
    admin_only_customer: `An admin only project cannot be given to a customer: switch admin only off first.`,
    backup_plan_panel_only: "This backup plan backs up only the panel.",
    backup_plan_last_project: "This is the last project in the backup plan.",
    private_dns_choose_provider:
      "Choose a DNS provider that can create address records.",
    private_dns_provider_unsupported:
      "This DNS provider cannot create address records.",
    private_dns_requires_private:
      "Make the domain private before creating Tailscale DNS records.",
    private_dns_timeout: "DNS record review timed out.",
    private_dns_zone: withParams(
      ["name"],
      (p) => `No accessible Cloudflare zone for ${p.name}.`
    ),
    private_dns_list: withParams(
      ["name"],
      (p) => `Could not list DNS records for ${p.name}.`
    ),
    private_dns_many_records: withParams(
      ["name"],
      (p) => `Too many DNS records to review for ${p.name}.`
    ),
    admin_only_platform_only: `Admin only is only for projects without a customer.`,
    // Setup wizard and panel settings.
    panel_certificate_failed: withParams(
      ["host", "reason", "before"],
      (p) =>
        `Let's Encrypt could not issue a certificate for ${p.host}, so the panel stays on ${p.before}. Check that ${p.host} points to this server and port 80 is open. Details: ${p.reason}`
    ),
    panel_vhost_refused: withParams(
      ["error", "before"],
      (p) =>
        `nginx refused the new panel address, so the panel stays on ${p.before}. Details: ${p.error}`
    ),
    panel_not_managed:
      "The panel's web server config is not managed yet: run the installer again.",
    invalid_panel_host:
      "Enter a fully qualified name such as panel.example.com.",
    panel_host_taken: withParams(
      ["host"],
      (p) =>
        `${p.host} is a customer's domain. Pick a name of its own for the panel.`
    ),
    public_ip_required: "Enter an IPv4 or IPv6 address.",
    ip_echo_failed: withParams(
      ["endpoint", "errors"],
      (p) => `${p.endpoint} returned no address (${p.errors}).`
    ),
    invalid_ipv4: "Enter a public IPv4 address, like 203.0.113.10.",
    invalid_ipv6: "Enter a public IPv6 address, like 2001:db8::10.",
    invalid_mail_hostname:
      "Enter a fully qualified host name such as mail.example.com (not localhost or a short name).",
    invalid_acme_email: "Enter a valid email address for Let's Encrypt.",
    invalid_public_url:
      "Enter the address as http(s)://host[:port], without a path.",
    invalid_echo_url:
      "Enter an https:// URL that answers with the caller's address.",
    invalid_smtp_host: "Enter a valid SMTP host name.",
    invalid_smtp_port: "Enter a port number, like 587.",
    invalid_smtp_from:
      "Enter a sender address (name@example.com or Name <name@example.com>).",
    smtp_not_configured: "Outbound mail is not configured yet (SMTP settings).",
    mail_not_sent: withParams(
      ["error"],
      (p) => `The mail was not sent: ${p.error}`
    ),
    php_not_installed: withParams(
      ["version", "installed"],
      (p) =>
        `PHP ${p.version} is not installed on this server (installed: ${p.installed}).`
    ),
    invalid_shell_access: "Choose none, SFTP or SSH.",
    invalid_container_tier: "Choose standard or extended containers.",
    plan_trusted_tier: `A plan cannot be trusted: an admin sets that per project without a customer.`,
    alias_docroot: "An alias always serves the main domain's document root.",
    redirect_docroot: "A redirect has no document root.",
    redirect_url_not_allowed: "Only redirects take a redirect URL.",
    main_domain_remove: `The main domain is removed together with its ${w.project}.`,
    www_too_long: "The www name would be too long.",
    invalid_ssh_key: "This is not a valid SSH public key.",
    invalid_build_command:
      "Enter the build command on one line (at most 2000 characters).",
    invalid_publish_dir:
      "Enter a relative folder such as dist, public or . (no ..).",
    invalid_process_name:
      "Use lowercase letters, digits and -, starting with a letter (at most 32).",
    process_command_required: "Enter a command for the process.",
    invalid_container_port: "The container port must be 1 to 65535.",
    invalid_image:
      "Enter an image like nginx:1.27, ghcr.io/owner/app:1.0 or name@sha256:...",
    retain_at_least_one: "Keep at least one backup.",
    select_database: "Choose a database.",
    autoreply_subject_too_long:
      "The auto-reply subject must be one line of at most 200 characters.",
    autoreply_text_too_long:
      "The auto-reply text must be at most 4000 characters.",
    archive_inside_selection: "The archive cannot be inside the selection.",
    mail_host_alias:
      "This name is a mail host alias (Tools & Settings › Mail); remove the alias first.",
    backup_busy: `A backup or restore is running for this ${w.project}; wait for it to finish.`,
    app_stopped: "The site's app is stopped; start it first.",
    processes_need_node: "Processes need the Node.js runtime on this domain.",
    monitor_metric: "Choose what to watch.",
    monitor_threshold_percent: "Enter a percentage between 0 and 100.",
    monitor_threshold_minutes: "Enter a number of minutes between 1 and 10080.",
    monitor_duration: "Choose 5, 10, 15, 30 or 60 minutes.",
    monitor_duration_resolution: withParams(
      ["minutes"],
      (p) =>
        `This metric is only measured every ${p.minutes} minutes or so, so the duration must be at least ${p.minutes} minutes.`
    ),
    monitor_plan_unlimited: withParams(
      ["what"],
      (p) =>
        `This plan has unlimited ${p.what}, so there is no percentage to watch.`
    ),
    internal: "Something went wrong on the server.",
  },
  tr: {
    private_no_address:
      "Bu sunucunun Tailscale adresi yok, özel bir alan adına kimse ulaşamaz.",
    private_would_publish: withParams(
      ["name"],
      (p) => `${p.name} özel; bu alan adı onun sunduklarını herkese açardı.`
    ),
    private_shared_files: withParams(
      ["name"],
      (p) => `${p.name} aynı dosyaları herkese açık sunuyor. Önce onu özel yap.`
    ),
    private_needs_domain: `Alan adı olmayan bir ${w.project} özel olamaz. Önce bir alan adı ekle.`,
    private_redirect: withParams(
      ["from", "name"],
      (p) =>
        `${p.from}, özel alan adı ${p.name} adresine yönlendiriyor; herkese açık bir yönlendirme adını ele verir.`
    ),
    private_mail_on: withParams(
      ["name"],
      (p) =>
        `Önce ${p.name} için postayı kapat: posta ve webmail adları herkese açıktır.`
    ),
    private_no_mail: withParams(
      ["name"],
      (p) =>
        `${p.name} özel: posta ve webmail adları herkese açık olduğundan posta açılamaz.`
    ),
    private_no_probe: withParams(
      ["name"],
      (p) =>
        `${p.name} özel: dışarıdan hiçbir istek ona ulaşmaz, denetlenecek bir şey yok.`
    ),
    private_no_uptime: withParams(
      ["name"],
      (p) => `${p.name} özel: erişilebilirlik kontrolü ona ulaşamaz.`
    ),
    private_no_http3: withParams(
      ["name"],
      (p) => `${p.name} özel: özel alan adlarında HTTP/3 yoktur.`
    ),
    private_needs_dns01: withParams(
      ["name"],
      (p) =>
        `${p.name} özel: Let's Encrypt ona HTTP üzerinden ulaşamaz. Bir DNS sağlayıcısıyla DNS-01 doğrulamasını kullan.`
    ),
    server_name_reserved: withParams(
      ["name", "reserved"],
      (p) => `${p.name}, bir sunucu hizmetine ayrılmış (${p.reserved}).`
    ),
    mail_dns_required: withParams(
      ["domain"],
      (p) =>
        `${p.domain} için postayı etkinleştirmek üzere MX kaydını bu sunucudaki bir posta ana makinesine veya A/AAAA kaydını bu sunucunun genel IP adresine yönlendir.`
    ),
    certificate_dns_required: withParams(
      ["name", "host"],
      (p) =>
        `${p.name} için sertifika istemek üzere ${p.host} A/AAAA kaydını bu sunucunun genel IP adresine yönlendir veya Cloudflare proxy’sini etkinleştir.`
    ),
    invalid_email: "Geçerli bir e-posta adresi gir.",
    name_required: "Bir ad gir.",
    invalid_phone: "Geçerli bir telefon numarası gir.",
    too_long: (n) => `Bu çok uzun (en fazla ${n} karakter).`,
    invalid_domain: "example.com gibi geçerli bir alan adı gir.",
    end_in_past: "Bitiş tarihi geçmişte.",
    end_before_start: "Bitiş tarihi başlangıçtan önce olamaz.",
    invalid_php_version: "Bu PHP sürümü geçerli değil.",
    negative_limit: "Limitler negatif olamaz.",
    invalid_repo_url:
      "Geçerli bir depo adresi gir (https://, ssh:// ya da user@host:yol).",
    invalid_branch: "Geçerli bir dal adı gir.",
    confirm_mismatch: "Onay metni eşleşmiyor.",
    nothing_to_change: "Değişecek bir şey yok.",
    password_mismatch: "Parolalar eşleşmiyor.",
    password_too_short: (n) => `Parola en az ${n} karakter olmalı.`,
    wrong_password: "Mevcut parola doğru değil.",
    invalid_totp: "Bu kod geçerli değil. Tekrar dene.",
    user_exists: "Bu e-postayla bir giriş zaten var.",
    totp_already_enabled: "İki adımlı doğrulama zaten açık.",
    totp_not_started: "İki adımlı doğrulama kurulumunu yeniden başlat.",
    last_admin: "Son yönetici silinemez veya devre dışı bırakılamaz.",
    own_login: "Kendi girişini devre dışı bırakamazsın.",
    invite_not_found: "Bu bağlantı geçerli değil veya süresi dolmuş.",
    invalid_domain_kind:
      "Alan adı, alt alan adı, takma ad ya da yönlendirme seç.",
    invalid_redirect_url:
      "https://example.com/yol gibi bir yönlendirme adresi gir.",
    redirect_to_self: "Bir alan adı kendisine yönlendirilemez.",
    invalid_redirect_code: "Yönlendirme kodu 301, 302, 307 ya da 308 olmalı.",
    invalid_docroot:
      "Belge kökü için site/public gibi göreli bir klasör kullan.",
    subdomain_outside: `Alt alan adı bu ${w.projenin} bir alan adının altında olmalı.`,
    invalid_database_name:
      "Veritabanı adında a-z, 0-9 ve _ kullan (önekle birlikte en fazla 32 karakter).",
    password_required: "Veritabanı parolasını gir.",
    dump_not_utf8: "Döküm geçerli UTF-8 değil.",
    dump_too_large: (n) => `Döküm ${n} MB'tan büyük; CLI'yi kullan.`,
    import_failed: "İçe aktarma başarısız oldu.",
    acme_failed: "Let's Encrypt sertifikayı oluşturamadı.",
    dns_txt_missing:
      "TXT kaydı henüz ad sunucularında görünmüyor. Kaydı kontrol et ve bir dakika sonra tekrar dene.",
    dns_failed: "DNS sağlayıcısı TXT kaydını yayımlayamadı.",
    dns_manual_renewal:
      "Wildcard sertifika yalnızca DNS sağlayıcısıyla otomatik yenilenir. Yeniden al ve TXT kaydını doğrula.",
    invalid_dns_provider_name: "DNS sağlayıcısı için bir ad gir.",
    invalid_dns_provider_token: "API token'ı geçerli değil.",
    invalid_dns_provider_url: "Adres geçerli değil.",
    invalid_dns_provider_kind: "Bilinmeyen DNS sağlayıcı türü.",
    dns_provider_token_required: "API token'ını gir.",
    dns_provider_in_use: (n) =>
      `${n} alan adı bu DNS sağlayıcısını hâlâ kullanıyor; önce onları değiştir.`,
    backup_quota_count: (n) =>
      `Plan ${n} yerel yedeğe izin veriyor. Önce birini sil.`,
    backup_quota_size: (n) =>
      `Plan ${n} MB yerel yedeğe izin veriyor. Önce birini sil.`,
    auto_renew_letsencrypt_only:
      "Otomatik yenileme yalnızca Let's Encrypt sertifikalarında çalışır.",
    invalid_path: "Bu yol geçerli değil.",
    limit_exceeded: "Bir limit aşıldı.",
    upload_too_large: (n) => `Dosya ${n} MB yükleme limitinden büyük.`,
    invalid_mode: "İzinleri 644 gibi sekizlik bir sayı olarak gir.",
    archive_not_zip: "Arşiv adı .zip ile bitmeli.",
    unsupported_archive:
      "Desteklenmeyen arşiv: .zip, .tar.gz ya da .tgz kullan.",
    move_into_itself: "Bir klasör kendi içine taşınamaz.",
    home_folder: "Ana klasörün kendisi değiştirilemez.",
    nothing_selected: "Hiçbir şey seçilmedi.",
    invalid_token_name:
      "Anahtar adı a-z, 0-9, . _ - içeren 1-40 karakter olmalı.",
    search_empty: "Bir arama terimi gir.",
    search_too_long: "Arama terimi çok uzun.",
    reference_missing: "Bağlı bir kayıt artık yok.",
    out_of_range: "Bir değer aralık dışında.",
    already_exists: "Bu zaten var.",
    domain_in_use: "Bu alan adı zaten kullanılıyor.",
    project_name_taken: "Bu ad başka bir projede kullanılıyor.",
    project_name_required: "Bu proje bir adla açıldı, adı boş bırakılamaz.",
    project_name_invalid:
      'Proje adında en az bir harf olmalı; en çok 60 karakter olabilir ve < > " \\ içeremez.',
    customer_needs_domain:
      "Müşteri aboneliğinin bir alan adı olmalı. Önce projeye alan adı ekle.",
    customer_project_name:
      "Müşteri aboneliği adıyla değil, alan adıyla anılır.",
    project_without_domain: `Bu ${w.projenin} henüz alan adı yok. Önce bir tane ekle.`,
    domain_of_other_subscription: `Bu ad başka bir ${w.projenin} alan adının altında.`,
    domain_limit: (n) =>
      `Paket ana alan adı dahil ${n} alan adına izin veriyor.`,
    database_limit: (n) =>
      `Paket bu ${w.proje} için ${n} veritabanına izin veriyor.`,
    subscription_suspended: `${w.Proje} askıya alınmış.`,
    deployment_running: "Bir dağıtım sürüyor; bitmesini bekle.",
    term_ended: "Süre doldu; önce bitiş tarihini uzat.",
    term_not_ended: "Süre henüz dolmadı.",
    plan_in_use: (n) =>
      `Paketi ${n} abonelik kullanıyor; önce onları taşı ya da sil.`,
    customer_in_use: (n) =>
      `Müşterinin ${n} aboneliği var; önce onları taşı ya da sil.`,
    disk_full: "Pakette yeterli disk alanı kalmadı.",
    invalid_mail_address:
      "@ işaretinden önce a-z, 0-9, nokta, - ve _ kullan (başta ve sonda nokta olmasın).",
    invalid_mail_target: "Geçerli e-posta adresleri gir, ör. ad@example.com.",
    mail_target_required: "En az bir hedef adres gir.",
    mail_alias_to_itself: "Bir adres kendisine yönlendirilemez.",
    mail_keep_copy_needs_targets:
      "Yönlendirme adresi yoksa posta kutusu iletileri her zaman saklar.",
    invalid_mail_password: "Parola 8 ile 128 karakter arasında olmalı.",
    invalid_quota: "MB cinsinden bir kota gir.",
    quota_required: "Paketin disk sınırı var, kota sınırsız olamaz.",
    autoreply_incomplete: "Otomatik yanıt için konu ve metin gerekli.",
    mail_kind_unsupported:
      "E-posta ana alan adında, ek alan adlarında ve alt alan adlarında çalışır.",
    mailbox_limit: (n) =>
      `Paket bu ${w.proje} için ${n} posta kutusuna izin veriyor.`,
    mail_disk_full: (n) =>
      `Paketin diskinde posta kutuları için ${n} MB daha yer var.`,
    quota_over_plan_disk: (n) =>
      `Kota paketin diskini (${n} MB) aşamaz. Sınırsız için 0 gir.`,
    subscription_disk_full: `${w.Projenin} diski dolu, yeni posta kutusu eklenemez.`,
    mail_address_taken: "Bu adreste bir posta kutusu veya takma ad var.",
    mail_not_enabled: "Bu alan adında e-posta açık değil.",
    permission_denied: "İzin yok.",
    upload_offset_mismatch: "Yükleme senkronunu kaybetti; tekrar dene.",
    engine_disabled: "Bu veritabanı motoru bu sunucuda yapılandırılmamış.",
    directory_not_empty: "Klasör boş değil.",
    subscription_not_found: `Bu ${w.proje} artık yok.`,
    customer_not_found: "Bu müşteri artık yok.",
    plan_not_found: "Bu paket artık yok.",
    domain_not_found: "Bu alan adı artık yok.",
    database_not_found: "Bu veritabanı artık yok.",
    file_not_found: "Bu dosya ya da klasör artık yok.",
    git_repository_not_found: "Bağlı bir depo yok.",
    deployment_not_found: "Bu dağıtım artık yok.",
    certificate_not_found: "Bu alan adının sertifikası yok.",
    cron_job_not_found: "Bu cron görevi artık yok.",
    invalid_schedule:
      "Geçerli bir zamanlama değil. 5 alan (dakika saat gün ay haftagünü) ya da @daily, @hourly, ... kullan.",
    invalid_timeout: "Zaman aşımı 1 ile 86400 saniye arasında olmalı.",
    invalid_command: "Bir komut gir (en fazla 4096 karakter).",
    invalid_runtime: "Statik, PHP ya da Node.js seç.",
    invalid_workdir:
      "Çalışma dizini harf, rakam, '.', '_' ve '-' içeren göreli bir yol olmalı.",
    redirect_no_runtime: "Yönlendirmenin çalışma ortamı olmaz.",
    invalid_env:
      "Değişken adları harf, rakam ve _ içerir (PORT, HOST, HOME, USER, LOGNAME olamaz).",
    env_value_required: "Yeni bir değişkenin değeri olmalı.",
    env_duplicate: "Bir değişken adı iki kez kullanılmış.",
    invalid_cpu_limit: "CPU 0 (sınırsız) ile 6400 % arasında olmalı.",
    invalid_memory_limit:
      "Bellek 0 (sınırsız) ya da 16 ile 1048576 MB arasında olmalı.",
    invalid_tasks_limit:
      "İşlem sayısı 0 (sınırsız) ile 1000000 arasında olmalı.",
    cron_limit: (n) => `Bir ${w.projede} en fazla ${n} cron görevi olabilir.`,
    not_an_app: "Bu domain bir Node.js uygulaması çalıştırmıyor.",
    no_free_port: "Bu sunucuda boş uygulama portu kalmadı.",
    unauthorized: "Oturumun sona erdi, tekrar giriş yap.",
    invalid_credentials: "E-posta ya da parola yanlış.",
    forbidden: "Buna erişimin yok.",
    trusted_admin_only: `Güvenilir projede bunu yalnız yönetici yapabilir: konteynerleri root olarak çalışabilir.`,
    plan_backup_operator_only:
      "Bu yedeği sunucunun yedekleme planı aldı. Yalnız sunucu işletmecisi silebilir.",
    trusted_confirm_required: `Projeyi güvenilir yapmadan önce yerinde kalanları onayla.`,
    admin_only_confirm_required: `Projeyi personelden gizlemeden önce yerinde kalanları onayla.`,
    admin_only_customer: `Yalnız yöneticiye açık bir proje müşteriye verilemez: önce bunu kapat.`,
    backup_plan_panel_only: "Bu yedekleme planı yalnızca paneli yedekler.",
    backup_plan_last_project: "Bu, yedekleme planındaki son proje.",
    private_dns_choose_provider:
      "Adres kaydı oluşturabilen bir DNS sağlayıcısı seçin.",
    private_dns_provider_unsupported:
      "Bu DNS sağlayıcısı adres kaydı oluşturamıyor.",
    private_dns_requires_private:
      "Tailscale DNS kaydı oluşturmadan önce alan adını özel yapın.",
    private_dns_timeout: "DNS kayıtları kontrol edilirken zaman aşımı oldu.",
    private_dns_zone: withParams(
      ["name"],
      (p) => `${p.name} için erişilebilir Cloudflare bölgesi bulunamadı.`
    ),
    private_dns_list: withParams(
      ["name"],
      (p) => `${p.name} için DNS kayıtları listelenemedi.`
    ),
    private_dns_many_records: withParams(
      ["name"],
      (p) => `${p.name} için incelenemeyecek kadar çok DNS kaydı var.`
    ),
    admin_only_platform_only: `Yalnız yöneticiye açma yalnız müşterisiz projelerde olur.`,
    // Kurulum sihirbazı ve panel ayarları.
    panel_certificate_failed: withParams(
      ["host", "reason", "before"],
      (p) =>
        `Let's Encrypt ${p.host} için sertifika veremedi; panel ${p.before} adresinde kalıyor. ${p.host} adının bu sunucuyu gösterdiğini ve 80 portunun açık olduğunu kontrol et. Ayrıntı: ${p.reason}`
    ),
    panel_vhost_refused: withParams(
      ["error", "before"],
      (p) =>
        `nginx yeni panel adresini kabul etmedi; panel ${p.before} adresinde kalıyor. Ayrıntı: ${p.error}`
    ),
    panel_not_managed:
      "Panelin web sunucusu ayarı henüz yönetilmiyor: kurulum betiğini yeniden çalıştır.",
    invalid_panel_host: "panel.example.com gibi tam bir alan adı gir.",
    panel_host_taken: withParams(
      ["host"],
      (p) => `${p.host} bir müşterinin alan adı. Panel için ayrı bir ad seç.`
    ),
    public_ip_required: "Bir IPv4 ya da IPv6 adresi gir.",
    ip_echo_failed: withParams(
      ["endpoint", "errors"],
      (p) => `${p.endpoint} adres döndürmedi (${p.errors}).`
    ),
    invalid_ipv4: "203.0.113.10 gibi genel bir IPv4 adresi gir.",
    invalid_ipv6: "2001:db8::10 gibi genel bir IPv6 adresi gir.",
    invalid_mail_hostname:
      "mail.example.com gibi tam bir sunucu adı gir (localhost ya da kısa ad olmaz).",
    invalid_acme_email: "Let's Encrypt için geçerli bir e-posta adresi gir.",
    invalid_public_url:
      "Adresi yol olmadan http(s)://sunucu[:port] biçiminde gir.",
    invalid_echo_url:
      "İsteği yapanın adresini döndüren bir https:// adresi gir.",
    invalid_smtp_host: "Geçerli bir SMTP sunucu adı gir.",
    invalid_smtp_port: "587 gibi bir port numarası gir.",
    invalid_smtp_from:
      "Bir gönderen adresi gir (ad@example.com ya da Ad <ad@example.com>).",
    smtp_not_configured: "Giden posta henüz ayarlanmadı (SMTP ayarları).",
    mail_not_sent: withParams(
      ["error"],
      (p) => `E-posta gönderilemedi: ${p.error}`
    ),
    php_not_installed: withParams(
      ["version", "installed"],
      (p) =>
        `PHP ${p.version} bu sunucuda kurulu değil (kurulu olanlar: ${p.installed}).`
    ),
    invalid_shell_access: "Yok, SFTP ya da SSH seç.",
    invalid_container_tier: "Standart ya da genişletilmiş konteyner seç.",
    plan_trusted_tier: `Paket güvenilir (trusted) olamaz: bunu yönetici müşterisiz projelerde tek tek ayarlar.`,
    alias_docroot: "Takma ad her zaman ana alan adının belge kökünü sunar.",
    redirect_docroot: "Yönlendirmenin belge kökü olmaz.",
    redirect_url_not_allowed:
      "Yönlendirme adresini yalnız yönlendirmeler alır.",
    main_domain_remove: `Ana alan adı ${w.projesiyle} birlikte silinir.`,
    www_too_long: "www adı çok uzun olur.",
    invalid_ssh_key: "Bu geçerli bir SSH açık anahtarı değil.",
    invalid_build_command:
      "Derleme komutunu tek satırda gir (en fazla 2000 karakter).",
    invalid_publish_dir:
      "dist, public ya da . gibi göreli bir klasör gir (.. olmaz).",
    invalid_process_name:
      "Küçük harf, rakam ve - kullan; harfle başlasın (en fazla 32).",
    process_command_required: "Süreç için bir komut gir.",
    invalid_container_port: "Konteyner portu 1 ile 65535 arasında olmalı.",
    invalid_image:
      "nginx:1.27, ghcr.io/owner/app:1.0 ya da name@sha256:... gibi bir imaj gir.",
    retain_at_least_one: "En az bir yedek tut.",
    select_database: "Bir veritabanı seç.",
    autoreply_subject_too_long:
      "Otomatik yanıt konusu tek satır ve en fazla 200 karakter olmalı.",
    autoreply_text_too_long:
      "Otomatik yanıt metni en fazla 4000 karakter olmalı.",
    archive_inside_selection: "Arşiv, seçilen öğelerin içinde olamaz.",
    mail_host_alias:
      "Bu ad bir posta sunucusu takma adı (Araçlar ve Ayarlar › Posta); önce takma adı kaldır.",
    backup_busy: `Bu ${w.proje} için bir yedekleme ya da geri yükleme sürüyor; bitmesini bekle.`,
    app_stopped: "Sitenin uygulaması durmuş; önce başlat.",
    processes_need_node:
      "Süreçler bu alan adında Node.js çalışma ortamı ister.",
    monitor_metric: "İzlenecek şeyi seç.",
    monitor_threshold_percent: "0 ile 100 arasında bir yüzde gir.",
    monitor_threshold_minutes: "1 ile 10080 arasında bir dakika sayısı gir.",
    monitor_duration: "5, 10, 15, 30 veya 60 dakikayı seç.",
    monitor_duration_resolution: withParams(
      ["minutes"],
      (p) =>
        `Bu ölçüm yalnızca yaklaşık ${p.minutes} dakikada bir yapılır; süre en az ${p.minutes} dakika olmalı.`
    ),
    monitor_plan_unlimited: withParams(
      ["what"],
      (p) =>
        `Bu planda ${p.what === "CPU" ? "CPU" : p.what === "memory" ? "bellek" : "disk"} sınırsız; izlenecek bir yüzde yok.`
    ),
    internal: "Sunucu hatası oluştu.",
  },
}))
