<?php
// metrial: phpMyAdmin's configuration (installed by scripts/adminer-setup.sh, root-owned, the
// same for every server). One local MariaDB/MySQL server, `signon` authentication only: the
// panel's one-time token, redeemed by metrial.php, is the only way in. No login form, no other
// server, no setup script, no configuration storage. See docs/install.md#database-web-ui.

declare(strict_types=1);

$metrialHttps = !empty($_SERVER['HTTPS']) && $_SERVER['HTTPS'] !== 'off';

// 32 random bytes made at install (`/etc/metrial/phpmyadmin.blowfish`, 64 hex, readable by the
// pool only). Signon does not use cookie encryption, but phpMyAdmin wants a key all the same.
$metrialSecretFile = getenv('METRIAL_PMA_BLOWFISH_FILE') ?: '/etc/metrial/phpmyadmin.blowfish';
$metrialSecret = is_readable($metrialSecretFile) ? trim((string) file_get_contents($metrialSecretFile)) : '';
$cfg['blowfish_secret'] = strlen($metrialSecret) === 64 && ctype_xdigit($metrialSecret) ? hex2bin($metrialSecret) : '';

$i = 1;
$cfg['Servers'][$i]['auth_type'] = 'signon';
$cfg['Servers'][$i]['SignonSession'] = 'MetrialSignon';
// Same parameters as metrial.php uses for the session it fills.
$cfg['Servers'][$i]['SignonCookieParams'] = ['lifetime' => 0, 'path' => '/phpmyadmin/', 'domain' => '',
    'secure' => $metrialHttps, 'httponly' => true, 'samesite' => 'Lax'];
$cfg['Servers'][$i]['SignonURL'] = '/phpmyadmin/metrial.php';
$cfg['Servers'][$i]['LogoutURL'] = '/phpmyadmin/metrial.php';
// Replaced by the signon session (the panel's database server); never from the browser.
$cfg['Servers'][$i]['host'] = '127.0.0.1';
$cfg['Servers'][$i]['port'] = '';
$cfg['Servers'][$i]['compress'] = false;
$cfg['Servers'][$i]['AllowRoot'] = false;
$cfg['Servers'][$i]['AllowNoPassword'] = false;
// The signon session adds `only_db` (the one database); system schemas stay out of sight too.
$cfg['Servers'][$i]['hide_db'] = '^(information_schema|performance_schema|mysql|sys)$';
// No configuration storage (`pmadb`): nothing of phpMyAdmin's own is written to any database.
$cfg['Servers'][$i]['pmadb'] = '';
$cfg['ZeroConf'] = false;
$cfg['PmaNoRelation_DisableWarning'] = true;

$cfg['AllowArbitraryServer'] = false;
$cfg['ServerDefault'] = 1;
$cfg['NavigationDisplayServers'] = false;
$cfg['ShowCreateDb'] = false;
$cfg['ShowChgPassword'] = false;
$cfg['ShowPhpInfo'] = false;
$cfg['ShowGitRevision'] = false;
$cfg['VersionCheck'] = false;
$cfg['SendErrorReports'] = 'never';
$cfg['LoginCookieValidityDisableWarning'] = true;
$cfg['SuhosinDisableWarning'] = true;
$cfg['MysqlSslWarningSafeHosts'] = ['127.0.0.1', 'localhost', '::1'];
$cfg['DefaultLang'] = 'en';

// Twig cache and uploads in the pool's own folder (0700 metrial-adminer); no server-side
// upload or save folders.
$cfg['TempDir'] = getenv('METRIAL_PMA_TEMP_DIR') ?: '/var/lib/metrial/adminer/phpmyadmin-tmp';
$cfg['UploadDir'] = '';
$cfg['SaveDir'] = '';
