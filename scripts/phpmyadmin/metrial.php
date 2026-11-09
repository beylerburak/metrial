<?php
// metrial: phpMyAdmin's only way in. nginx serves it as /phpmyadmin/metrial.php and phpMyAdmin's
// `signon` authentication sends every visitor without a login here (SignonURL, LogoutURL).
//
// With `?metrial=<token>` it redeems the panel's single-use token (localhost only, with the shared
// secret file), puts the temporary one-database account into the signon session phpMyAdmin reads,
// limits phpMyAdmin to that database (`only_db`) and redirects into it. Without a valid token it
// ends any signon session and shows a short "open it from the panel" page: phpMyAdmin has no login
// form of its own. See docs/install.md#database-web-ui and config.inc.php next to this file.

declare(strict_types=1);

const METRIAL_SIGNON_SESSION = 'MetrialSignon';
const METRIAL_PATH = '/phpmyadmin/';

/** Same cookie parameters as `SignonCookieParams` in config.inc.php (phpMyAdmin reopens it). */
function metrial_cookie_params(): array
{
    $https = !empty($_SERVER['HTTPS']) && $_SERVER['HTTPS'] !== 'off';
    return ['lifetime' => 0, 'path' => METRIAL_PATH, 'domain' => '', 'secure' => $https,
        'httponly' => true, 'samesite' => 'Lax'];
}

function metrial_headers(): void
{
    header('Cache-Control: no-store');
    header('Referrer-Policy: no-referrer');
    header('X-Frame-Options: DENY');
    header("Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'none'");
}

/** The page for a visitor without a (valid) token: no details on why. */
function metrial_page(string $lang, bool $expired): never
{
    $tr = $lang === 'tr';
    $title = $tr ? 'Veritabanını panelden açın' : 'Open the database from the panel';
    $text = $expired
        ? ($tr ? 'Bu bağlantının süresi doldu ya da zaten kullanıldı. Veritabanını panelde açıp "phpMyAdmin\'de aç" seçeneğini kullanın.'
               : 'This link has expired or was already used. Open the database in the panel and choose "Open in phpMyAdmin".')
        : ($tr ? 'phpMyAdmin\'e yalnız panelden girilir: veritabanının menüsünde "phpMyAdmin\'de aç" seçeneğini kullanın.'
               : 'phpMyAdmin is opened from the panel only: choose "Open in phpMyAdmin" in the database\'s menu.');
    http_response_code(403);
    header('Content-Type: text/html; charset=utf-8');
    metrial_headers();
    echo '<!doctype html><html lang="' . ($tr ? 'tr' : 'en') . '"><meta charset="utf-8">'
        . '<meta name="viewport" content="width=device-width,initial-scale=1"><meta name="color-scheme" content="light dark">'
        . '<title>phpMyAdmin</title><style>'
        . 'body{font:15px/1.5 system-ui,-apple-system,"Segoe UI",sans-serif;margin:0;min-height:100vh;display:grid;place-items:center;background:#fafafa;color:#171717}'
        . 'main{max-width:28rem;margin:1rem;padding:1.5rem;border:1px solid #e5e5e5;border-radius:12px;background:#fff}'
        . 'h1{font-size:1.05rem;font-weight:600;margin:0 0 .5rem}p{margin:0;color:#525252}'
        . '@media (prefers-color-scheme:dark){body{background:#0a0a0a;color:#fafafa}main{background:#171717;border-color:#262626}p{color:#a3a3a3}}'
        . '</style><main><h1>' . htmlspecialchars($title) . '</h1><p>' . htmlspecialchars($text) . '</p></main></html>';
    exit;
}

/** Redeems a token at the panel; returns the decoded answer or null. */
function metrial_redeem(string $token): ?array
{
    $url = getenv('METRIAL_ADMINER_REDEEM_URL');
    $secretFile = getenv('METRIAL_ADMINER_SECRET_FILE');
    if (!$url || !$secretFile) {
        return null;
    }
    $secret = is_readable($secretFile) ? trim((string) file_get_contents($secretFile)) : '';
    if ($secret === '') {
        return null;
    }
    $context = stream_context_create(['http' => [
        'method' => 'POST',
        'header' => "Content-Type: application/json\r\nX-Metrial-Adminer-Secret: $secret\r\n",
        'content' => json_encode(['token' => $token]),
        'timeout' => 5,
        'follow_location' => 0,
        'ignore_errors' => true,
    ]]);
    $body = @file_get_contents($url, false, $context);
    $status = isset($http_response_header[0]) && preg_match('~ (\d{3})~', $http_response_header[0], $m) ? (int) $m[1] : 0;
    if ($body === false || $status !== 200) {
        return null;
    }
    $data = json_decode($body, true);
    if (!is_array($data)) {
        return null;
    }
    foreach (['ui', 'driver', 'server', 'username', 'password', 'db'] as $key) {
        if (!isset($data[$key]) || !is_string($data[$key]) || $data[$key] === '') {
            return null;
        }
    }
    // Only MariaDB/MySQL tokens made for phpMyAdmin (PostgreSQL opens in Adminer).
    if ($data['ui'] !== 'phpmyadmin' || $data['driver'] !== 'server'
        || !isset($data['expires_at']) || !is_int($data['expires_at'])) {
        return null;
    }
    $server = metrial_split_server($data['server']);
    if ($server === null) {
        return null;
    }
    [$data['host'], $data['port']] = $server;
    $data['lang'] = ($data['lang'] ?? 'en') === 'tr' ? 'tr' : 'en';
    return $data;
}

/** `host:port` or `[v6]:port` into [host, port]; null for anything else. */
function metrial_split_server(string $server): ?array
{
    if (preg_match('~^\[([0-9A-Fa-f:.]+)\]:(\d{1,5})$~', $server, $m)
        || preg_match('~^([A-Za-z0-9.-]+):(\d{1,5})$~', $server, $m)) {
        return [$m[1], $m[2]];
    }
    return null;
}

/** The language of the "open it from the panel" page: the panel's choice, else the browser's. */
function metrial_lang(): string
{
    $cookie = $_COOKIE['pma_lang_https'] ?? $_COOKIE['pma_lang'] ?? '';
    if (is_string($cookie) && $cookie !== '') {
        return $cookie === 'tr' ? 'tr' : 'en';
    }
    $accept = $_SERVER['HTTP_ACCEPT_LANGUAGE'] ?? '';
    return is_string($accept) && str_starts_with(strtolower($accept), 'tr') ? 'tr' : 'en';
}

session_name(METRIAL_SIGNON_SESSION);
session_set_cookie_params(metrial_cookie_params());
ini_set('session.use_strict_mode', '1');
ini_set('session.use_only_cookies', '1');
session_start();

$token = $_GET['metrial'] ?? null;
$sso = is_string($token) && preg_match('~^[0-9a-f]{16}\.[0-9a-f]{64}$~', $token) ? metrial_redeem($token) : null;

if ($sso === null) {
    // SignonURL, LogoutURL, a used or unknown token: whatever login this browser had is over.
    $_SESSION = [];
    session_destroy();
    $params = metrial_cookie_params();
    unset($params['lifetime']);
    setcookie(METRIAL_SIGNON_SESSION, '', ['expires' => 1] + $params);
    metrial_page(metrial_lang(), $token !== null);
}

// A fresh session id for the new login (never one the browser brought along).
session_regenerate_id(true);
$_SESSION = [
    'PMA_single_signon_user' => $sso['username'],
    'PMA_single_signon_password' => $sso['password'],
    'PMA_single_signon_host' => $sso['host'],
    'PMA_single_signon_port' => $sso['port'],
    // phpMyAdmin merges this into the server's settings: it lists and opens this database only
    // (the temporary account's privileges are the real barrier).
    'PMA_single_signon_cfgupdate' => ['only_db' => $sso['db']],
    'metrial_db' => $sso['db'],
    'metrial_expires' => $sso['expires_at'],
];
session_write_close();

metrial_headers();
header('Location: ' . METRIAL_PATH . 'index.php?' . http_build_query([
    'route' => '/database/structure',
    'db' => $sso['db'],
    'lang' => $sso['lang'],
]), true, 302);
exit;
